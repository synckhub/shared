//! A request to an assistant as the apps make it: it is counted, and a problem
//! is said in words.
use std::path::Path;

use async_channel::Receiver;
use tempfile::TempDir;

use super::{Assistant, Choice, Event, Message, Problem, Provider, ProviderUi as _, Served};
use crate::{l10n::tr, statistics};

/// One request being answered. Dropping it stops the assistant and deletes the
/// folder.
pub struct Turn {
    turn: ::agent::Turn,
    provider: Provider,
}

/// Send a prompt about `files`, which the assistant may edit and which are
/// deleted with the turn. `messages` reach it while it works.
pub fn ask(
    assistant: &Assistant,
    prompt: String,
    choice: &Choice,
    files: TempDir,
    messages: Receiver<Message>,
    served: Served,
) -> Result<Turn, String> {
    let provider = assistant.provider;
    let name = match provider {
        Provider::Claude => "claude",
        Provider::ChatGpt => "chatgpt",
    };
    statistics::count(&["assistant", "asked", name]);
    let turn = assistant.ask(prompt, choice, files, messages, served);
    Ok(Turn {
        turn: turn.map_err(|error| error.to_string())?,
        provider,
    })
}

impl Turn {
    /// Where the files are that the assistant works on.
    pub fn folder(&self) -> &Path {
        self.turn.folder()
    }

    /// All that has arrived since the last time, or `None` once the assistant
    /// has finished and its edits are in the folder.
    pub async fn next(&mut self) -> Result<Option<Vec<Event>>, String> {
        self.turn.next().await.map_err(|problem| match problem {
            Problem::Failed(detail) => detail,
            Problem::SignedOut => self.provider.signed_out().into(),
            Problem::NotInstalled => tr("agent-not-installed").into(),
        })
    }
}
