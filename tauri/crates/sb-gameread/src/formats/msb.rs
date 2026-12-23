/// One kind of entry in a map file, and where its fields are.
#[derive(Debug, Clone, Copy)]
pub struct MsbSection {
    /// The name of the section, by which the game finds it
    pub name: &'static str,
    /// Where in the entry its type is
    pub type_at: i64,
    /// How many types the game knows, or 0 if that was not traced
    pub types: i32,
    /// Fields the game turns from offsets into pointers when they are not 0
    pub pointers: &'static [i64],
    /// Those of them it uses without asking whether they are 0
    pub needed: &'static [i64],
    /// The pointer to the block with the entity ID, or 0, and where in that block the ID is
    pub entity: (i64, i64),
}

/// How a game lays out its map files.
#[derive(Debug, Clone, Copy)]
pub struct MsbLayout {
    pub sections: &'static [MsbSection],
    /// Where in a part the index of its model is
    pub model_at: i64,
    /// The pointer in an event to the block that starts with the indexes of a part and a region, or 0
    pub event_in: i64,
    /// Where the position is in a part and in a region: 9 and 6 floats
    pub vectors: (i64, i64),
    /// The event type of treasures, the pointer to the block with their part, and where in it that is
    pub treasure: Option<(i32, i64, i64)>,
    /// 64-bit offsets and a header. Otherwise 32-bit and none
    pub wide: bool,
    /// UTF-16 names. Otherwise Shift-JIS
    pub utf16: bool,
    /// Where in a region its shape and the pointer to the size of that shape are
    pub shape: (i64, i64),
    /// The type and the model index are smaller in Dark Souls II
    pub small: bool,
}

impl MsbLayout {
    pub(crate) const DEFAULT: Self = Self {
        sections: &[],
        model_at: 0,
        event_in: 0,
        vectors: (0, 0),
        treasure: None,
        wide: true,
        utf16: true,
        shape: (0x10, 0x48),
        small: false,
    };
}
