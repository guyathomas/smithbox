use crate::{Result, TaskContext};

/// Merges one type of file for the merge of whole mod folders. Each implementation is registered for itself. For a
/// file nobody takes, the user picks one version. Implemented by the `-merge` packages.
pub trait FullModMerger: Send + Sync {
    /// Whether it merges this file, by its path in the game without `.dcx`.
    fn takes(&self, path: &str) -> bool;

    fn merge(&self, cx: &TaskContext, file: MergeInput) -> Result<MergeOutput>;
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
