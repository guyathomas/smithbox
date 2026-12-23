use std::sync::Arc;

use crate::{Host, Project, Result};

/// Puts something into each project that is opened, for a crate without an editor: a part, a document, or the hook on files
/// being written. That is `ProjectFiles::before_write`, and there is only one, which the game file check has. Every crate that
/// needs it registers an extension of its own.
pub trait ProjectExtension: Send + Sync {
    /// Runs when the files and the model of the project are in it, and before any editor loads. The host doesn't have the
    /// project yet, so a thread that is started here and asks for it at once is told that it is closed. This only registers
    /// things: it reads no file and doesn't wait for another program. What it keeps of the host must be a `Weak`, as the host
    /// keeps the project.
    ///
    /// An error or a panic is a warning in the log. The project opens without what this would have added.
    fn opened(&self, host: &Arc<Host>, project: &mut Project) -> Result<()>;
}
