use crate::{Result, TaskContext};

/// Merges one type of file for the merge of whole mod folders. Each implementation is registered for itself. For a
/// file nobody takes, the user picks one version. Implemented by the `-merge` packages.
pub trait FullModMerger: Send + Sync {
    /// Whether it merges this file, by its path in the game without `.dcx`.
    fn takes(&self, path: &str) -> bool;

    /// Merge in source order, taking the last version of each conflicting item.
    fn merge(&self, cx: &TaskContext, file: MergeInput) -> Result<MergeOutput> {
        self.merge_with(cx, file, &mut |_| true)
    }

    /// The user's choice for one item may differ from the default order of the mods.
    /// `resolve` returns true to take the incoming item and false to keep the earlier one.
    fn merge_with(
        &self,
        cx: &TaskContext,
        file: MergeInput,
        resolve: &mut dyn FnMut(Conflict<'_>) -> bool,
    ) -> Result<MergeOutput>;
}

/// All contents are decompressed.
#[derive(Debug, Clone, Copy)]
pub struct MergeInput<'a> {
    pub path: &'a str,
    /// The game's own file, if it has one.
    pub vanilla: Option<&'a [u8]>,
    /// The version of each mod, the one that wins a conflict last.
    pub mods: &'a [ModFile<'a>],
}

#[derive(Debug, Clone, Copy)]
pub struct ModFile<'a> {
    /// The name of the mod, for the report.
    pub name: &'a str,
    pub bytes: &'a [u8],
}

#[derive(Debug, Clone, Default)]
pub struct MergeOutput {
    pub bytes: Vec<u8>,
    /// Lines for the report.
    pub notes: Vec<String>,
    /// What two mods changed differently.
    pub conflicts: Vec<String>,
}

/// An individual decision inside a file, including a path relative to the file itself.
#[derive(Debug, Clone, Copy)]
pub struct Conflict<'a> {
    pub source: &'a str,
    pub path: &'a str,
    pub existing: &'a str,
    pub incoming: &'a str,
    pub reason: &'a str,
}
