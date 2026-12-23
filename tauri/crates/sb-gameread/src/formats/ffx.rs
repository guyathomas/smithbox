/// What kind of older effect file (FFX) a game takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FfxKind {
    #[default]
    None,
    /// A tree of nodes with a list of its offsets
    Nodes,
    /// A stream of objects with class names
    Objects,
}
