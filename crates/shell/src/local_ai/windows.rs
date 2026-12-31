use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread,
    time::Duration,
};

use async_channel::Sender;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows_core::{HRESULT, HSTRING, Interface};
use windows_future::{AsyncOperationProgressHandler, AsyncStatus, IAsyncInfo};

use super::{Availability, Error, Generation, Model, Request, Unsupported, Update};

mod abi;
use abi::Factory;

pub(super) struct WindowsModel;

struct Apartment(bool);

impl Apartment {
    fn enter() -> windows_core::Result<Self> {
        // The UI can already be in an STA. Only balance calls that succeeded.
        const RPC_E_CHANGED_MODE: HRESULT = HRESULT(0x80010106u32 as i32);
        match unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
            Ok(()) => Ok(Self(true)),
            Err(error) if error.code() == RPC_E_CHANGED_MODE => Ok(Self(false)),
            Err(error) => Err(error),
        }
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { RoUninitialize() };
        }
    }
}

const NO_RUNTIME: Availability = Availability::Unsupported(Unsupported::WindowsRuntime);

fn availability(factory: &Factory) -> Availability {
    // AIFeatureReadyState (Microsoft.Windows.AI.winmd).
    match factory.ready_state() {
        Ok(0) => Availability::Ready,
        Ok(1) => Availability::NeedsDownload,
        Ok(3) => Availability::Unsupported(Unsupported::WindowsDisabled),
        Ok(4) => Availability::Unsupported(Unsupported::WindowsCapability),
        Ok(6) => Availability::Unsupported(Unsupported::WindowsUpdate),
        Ok(2 | 5) => Availability::Unsupported(Unsupported::Platform),
        _ => NO_RUNTIME,
    }
}

impl Model for WindowsModel {
    fn availability(&self) -> Availability {
        let Ok(_apartment) = Apartment::enter() else {
            return NO_RUNTIME;
        };
        Factory::activate().map_or(NO_RUNTIME, |factory| availability(&factory))
    }

    fn generate(&self, request: &Request<'_>) -> Result<Generation, Error> {
        let (sender, receiver) = async_channel::unbounded();
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        let prompt = request.prompt();
        thread::Builder::new()
            .name("local-model".into())
            .spawn(move || {
                let result = run(&prompt, &sender, &stop);
                let _ = sender.try_send(Update::Done(result));
            })
            .map_err(|_| Error::Failed)?;
        Ok(Generation::new(receiver, move || {
            cancelled.store(true, Relaxed)
        }))
    }
}

const SCHEMA: &str = r#"{"type":"object","properties":{"text":{"type":"string"}},"required":["text"],"additionalProperties":false}"#;

fn run(prompt: &str, sender: &Sender<Update>, cancelled: &AtomicBool) -> Result<(), Error> {
    let _apartment = Apartment::enter().map_err(|_| Error::Unavailable(NO_RUNTIME))?;
    let factory = Factory::activate().map_err(|_| Error::Unavailable(NO_RUNTIME))?;
    let state = availability(&factory);
    if state != Availability::Ready {
        return Err(Error::Unavailable(state));
    }
    // EnsureReadyAsync can download models. Readiness is provisioned by
    // Windows, outside these selection actions.
    let creating = factory.create().map_err(|_| Error::Failed)?;
    wait(&creating.cast().map_err(|_| Error::Failed)?, cancelled)?;
    let model = creating.GetResults().map_err(|_| Error::Failed)?;
    let prompt = HSTRING::from(prompt);
    let usable = model
        .usable_prompt_length(&prompt)
        .map_err(|_| Error::Failed)?;
    if usable < prompt.len() as u64 {
        return Err(Error::TooLong);
    }
    if cancelled.load(Relaxed) {
        return Err(Error::Cancelled);
    }
    let streaming = model
        .generate(&prompt, &HSTRING::from(SCHEMA))
        .map_err(|_| Error::Failed)?;
    let updates = sender.clone();
    if streaming
        .SetProgress(
            &AsyncOperationProgressHandler::<abi::Response, HSTRING>::new(move |_, progress| {
                if let Ok(progress) = progress.ok()
                    && let Some(text) = partial_text(&progress.to_string_lossy())
                {
                    let _ = updates.try_send(Update::Text(text));
                }
                Ok(())
            }),
        )
        .is_err()
    {
        let _ = streaming.Cancel();
        return Err(Error::Failed);
    }
    wait(&streaming.cast().map_err(|_| Error::Failed)?, cancelled)?;
    let response = streaming.GetResults().map_err(|_| Error::Failed)?;
    // GenerateStructuredJsonResponseStatus (Microsoft.Windows.AI.Text.winmd).
    match response.status().map_err(|_| Error::Failed)? {
        0 => {
            let json = response.text().map_err(|_| Error::Failed)?;
            let output: Output =
                serde_json::from_str(&json.to_string_lossy()).map_err(|_| Error::Failed)?;
            let _ = sender.try_send(Update::Text(output.text));
            Ok(())
        }
        3 => Err(Error::TooLong),
        2 | 4 | 5 => Err(Error::Refused),
        _ => Err(Error::Failed),
    }
}

#[derive(serde::Deserialize)]
struct Output {
    text: String,
}

fn partial_text(json: &str) -> Option<String> {
    if let Ok(output) = serde_json::from_str::<Output>(json) {
        return Some(output.text);
    }
    let (key, value) = json.trim_start().strip_prefix('{')?.split_once(':')?;
    if key.trim() != r#""text""# {
        return None;
    }
    let value = value.trim().strip_prefix('"')?;
    // An incomplete escape (possibly a surrogate pair) can occupy at most
    // twelve ASCII bytes at the end of the cumulative JSON snapshot.
    for end in (value.len().saturating_sub(12)..=value.len()).rev() {
        let Some(prefix) = value.get(..end) else {
            continue;
        };
        if let Ok(text) = serde_json::from_str(&format!("\"{prefix}\"")) {
            return Some(text);
        }
    }
    None
}

fn wait(info: &IAsyncInfo, cancelled: &AtomicBool) -> Result<(), Error> {
    loop {
        if cancelled.load(Relaxed) {
            let _ = info.Cancel();
            return Err(Error::Cancelled);
        }
        match info.Status().map_err(|_| Error::Failed)? {
            AsyncStatus::Started => thread::sleep(Duration::from_millis(16)),
            AsyncStatus::Completed => return Ok(()),
            AsyncStatus::Canceled => return Err(Error::Cancelled),
            _ => return Err(Error::Failed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::partial_text;

    #[test]
    fn streams_decoded_text_from_cumulative_json() {
        assert_eq!(
            partial_text(r#"{"text":"clause \ud83d"#).as_deref(),
            Some("clause ")
        );
        assert_eq!(
            partial_text(r#"{"text":"clause \ud83d\ude00"#).as_deref(),
            Some("clause 😀")
        );
        assert_eq!(
            partial_text(r#"{"text":"clause"}"#).as_deref(),
            Some("clause")
        );
        assert_eq!(partial_text(r#"{"other":"clause"#), None);
    }
}
