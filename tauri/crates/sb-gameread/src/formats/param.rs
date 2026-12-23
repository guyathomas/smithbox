/// How a game finds a row by its ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParamLookup {
    /// In a list it sorts itself, with one entry for each ID (ER 1426D0AC0)
    #[default]
    Sorted,
    /// The same, but the list is taken to be as long as the file has rows (DS3 140316CC0, 140E24FF0)
    SortedFileCount,
    /// In the rows of the file, which must be in order (DS2S 14003E8F0)
    FileOrder,
}
