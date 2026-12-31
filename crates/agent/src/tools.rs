//! The tools an assistant gets: the app serves them itself, over the Model
//! Context Protocol on standard input and output, and they reach only the
//! request's folder. The assistant's own programs run no commands and touch no
//! files.
use std::{
    env,
    io::{self, StdinLock, StdoutLock},
    path::{Path, PathBuf},
};

/// The argument that starts the app as the tool server of one folder.
pub(crate) const ARGUMENT: &str = "--assistant-tools";

/// Serve the tools and exit when the app was started for that. Call it first in
/// `main`, before anything else starts.
pub fn serve_if_asked(serve: impl FnOnce(&Path, StdinLock<'_>, StdoutLock<'_>) -> io::Result<()>) {
    let mut arguments = env::args_os().skip(1);
    if arguments.next().as_deref() != Some(ARGUMENT.as_ref()) {
        return;
    }
    let Some(folder) = arguments.next().map(PathBuf::from) else {
        std::process::exit(2);
    };
    let served = serve(&folder, io::stdin().lock(), io::stdout().lock());
    std::process::exit(i32::from(served.is_err()));
}
