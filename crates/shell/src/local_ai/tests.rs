use std::{cell::Cell, rc::Rc};

use gpui_kit::TestAppContext;

use super::*;

struct Fake {
    availability: Availability,
    calls: Cell<usize>,
    cancelled: Rc<Cell<bool>>,
}

impl Fake {
    fn new(availability: Availability) -> Self {
        Self {
            availability,
            calls: Cell::new(0),
            cancelled: Rc::default(),
        }
    }
}

impl Model for Fake {
    fn availability(&self) -> Availability {
        self.availability
    }

    fn generate(&self, _: &Request<'_>) -> Result<Generation, Error> {
        self.calls.set(self.calls.get() + 1);
        let (sender, receiver) = async_channel::unbounded();
        sender.try_send(Update::Text("The buyer".into())).unwrap();
        sender
            .try_send(Update::Text("The buyer pays on Friday.".into()))
            .unwrap();
        sender.try_send(Update::Done(Ok(()))).unwrap();
        let cancelled = self.cancelled.clone();
        Ok(Generation::new(receiver, move || cancelled.set(true)))
    }
}

fn request(selection: &str) -> Request<'_> {
    Request {
        action: Action::Summarise,
        selection,
        instruction: "",
    }
}

#[gpui_kit::test]
async fn streams_revisable_snapshots_and_a_terminal_result(_: &mut TestAppContext) {
    let fake = Fake::new(Availability::Ready);
    let generation = start(&fake, &request("Payment falls due on Friday.")).unwrap();
    assert_eq!(generation.next().await, Update::Text("The buyer".into()));
    assert_eq!(
        generation.next().await,
        Update::Text("The buyer pays on Friday.".into())
    );
    assert_eq!(generation.next().await, Update::Done(Ok(())));
}

#[gpui_kit::test]
async fn dropping_a_running_generation_signals_cancel(_: &mut TestAppContext) {
    let fake = Fake::new(Availability::Ready);
    let generation = start(&fake, &request("Friday")).unwrap();
    assert!(matches!(generation.next().await, Update::Text(_)));
    assert!(!fake.cancelled.get());
    drop(generation);
    assert!(fake.cancelled.get());
}

#[test]
fn unavailable_or_oversize_requests_never_reach_the_model() {
    for availability in [
        Availability::NeedsDownload,
        Availability::Unsupported(Unsupported::Platform),
    ] {
        let fake = Fake::new(availability);
        assert!(
            matches!(start(&fake, &request("Friday")), Err(Error::Unavailable(state)) if state == availability)
        );
        assert_eq!(fake.calls.get(), 0);
    }
    let fake = Fake::new(Availability::Ready);
    let selection = "é".repeat(MAX_SELECTION_BYTES / 2 + 1);
    assert!(matches!(
        start(&fake, &request(&selection)),
        Err(Error::TooLong)
    ));
    assert!(matches!(
        start(
            &fake,
            &Request {
                instruction: &"a".repeat(MAX_INSTRUCTION_BYTES + 1),
                ..request("Friday")
            }
        ),
        Err(Error::InstructionTooLong)
    ));
    assert_eq!(fake.calls.get(), 0);
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "requires a ready Apple Intelligence model"]
fn real_model_streams_a_guided_rewrite() {
    let request = Request {
        action: Action::Rewrite,
        selection: "The Buyer shall remit USD 125.00 to the Seller on 15 January 2027.",
        instruction: "Use plainer language. Keep the amount and date exactly.",
    };
    let started = std::time::Instant::now();
    let generation = start(system(), &request).expect("start the on-device model");
    let mut first = None;
    let mut output = String::new();
    loop {
        match generation.updates.recv_blocking().expect("model event") {
            Update::Text(text) => {
                first.get_or_insert_with(|| started.elapsed());
                output = text;
            }
            Update::Done(result) => {
                result.expect("model completed a rewrite");
                break;
            }
        }
    }
    eprintln!(
        "first snapshot {:?}, finished {:?}: {output}",
        first.unwrap(),
        started.elapsed()
    );
    assert!(output.contains("USD 125.00"), "{output}");
    assert!(output.contains("15 January 2027"), "{output}");
}
