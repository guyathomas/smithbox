//! What the flags of an NGP's face mean: three bits for the size of enemy that can walk on it, four for its type, and four
//! attributes.

pub const LEVEL_MASK: u32 = 0x7;
pub const TYPE_MASK: u32 = 0x78;
pub const ATTRIBUTE_MASK: u32 = 0x780;
pub const KNOWN_MASK: u32 = LEVEL_MASK | TYPE_MASK | ATTRIBUTE_MASK;
/// The level that every enemy can walk on.
pub const DEFAULT_LEVEL: u32 = 7;

pub const LADDER_LANDING: u32 = 0x18;
pub const LADDER: u32 = 0x20;
pub const DROP: u32 = 0x40;

/// The types, with the names in their texts.
pub const TYPES: [(u32, &str); 16] = [
    (0x00, "Ground"),
    (0x08, "DoorApproach"),
    (0x10, "DoorThreshold"),
    (LADDER_LANDING, "LadderLanding"),
    (LADDER, "Ladder"),
    (0x28, "RopeEnd"),
    (0x30, "Rope"),
    (0x38, "Type38"),
    (DROP, "Drop"),
    (0x48, "EventArea"),
    (0x50, "Type50"),
    (0x58, "Water"),
    (0x60, "Type60"),
    (0x68, "Type68"),
    (0x70, "Type70"),
    (0x78, "Type78"),
];

/// The attributes, with the names in their texts.
pub const ATTRIBUTES: [(u32, &str); 4] =
    [(0x80, "Attribute80"), (0x100, "Blocked"), (0x200, "DoorClosed"), (0x400, "DoorPassable")];

/// What faces are coloured by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NgpColorBy {
    Flags,
    Type,
    Level,
    Attributes,
}

impl NgpColorBy {
    /// Faces with the same key have the same colour.
    pub fn key(self, flags: u32) -> u32 {
        match self {
            Self::Flags => flags,
            Self::Type => flags & TYPE_MASK,
            Self::Level => flags & LEVEL_MASK,
            Self::Attributes => flags & ATTRIBUTE_MASK,
        }
    }
}

pub fn with_level(flags: u32, level: u32) -> u32 {
    flags & !LEVEL_MASK | level & LEVEL_MASK
}

pub fn with_type(flags: u32, kind: u32) -> u32 {
    flags & !TYPE_MASK | kind & TYPE_MASK
}

pub fn type_name(flags: u32) -> &'static str {
    TYPES[((flags & TYPE_MASK) >> 3) as usize].1
}

pub fn attribute_names(flags: u32) -> impl Iterator<Item = &'static str> {
    ATTRIBUTES.into_iter().filter(move |(bit, _)| flags & bit != 0).map(|(_, name)| name)
}

/// The weights of enemies (0 to 7) that can walk on a level.
pub fn weights_admitted(level: u32) -> std::ops::Range<u32> {
    0..if level == 0 { 0 } else { (level + 1).min(8) }
}
