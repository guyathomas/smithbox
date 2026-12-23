use std::sync::Arc;

use crate::{Host, Project, Result};

/// Puts something into each project that is opened, for a crate without an editor: a part, a document, a hook on the
/// files that are written. Every crate that needs it registers one. Implemented by the game file check and the link to
/// the running game.
pub trait ProjectExtension: Send + Sync {
    /// Runs when the files and the model of the project are in it, and before any editor loads. The project is locked, so
    /// this only registers things: it reads no file and doesn't wait for another program. What it keeps of the host must
    /// be a `Weak`, as the host keeps the project.
    ///
    /// An error is a warning in the log. The project opens without what this would have added.
    fn opened(&self, host: &Arc<Host>, project: &mut Project) -> Result<()>;
}
