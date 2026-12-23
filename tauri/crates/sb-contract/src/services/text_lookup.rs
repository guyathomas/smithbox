use crate::Project;

/// The game's texts, with the project's edits. Implemented by script-text-core.
pub trait TextLookup: Send + Sync {
    /// `role` is what the C# program calls the FMG in its metadata and `TextFinder`: `Title_Characters`,
    /// `Talk_Messages`. `None` when the data isn't loaded or there is no such text.
    fn text(&self, project: &Project, role: &str, id: i32) -> Option<String>;
}
