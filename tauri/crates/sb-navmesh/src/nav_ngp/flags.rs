//! Body size, surface type and attributes are independent fields of the face flags.

pub const LEVEL: u32 = 0x07;
pub const TYPE: u32 = 0x78;
pub const ATTRIBUTES: u32 = 0x780;
pub const KNOWN: u32 = LEVEL | TYPE | ATTRIBUTES;
pub const DEFAULT_LEVEL: u32 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorBy {
    Flags,
    Type,
    Level,
    Attributes,
}

impl ColorBy {
    pub fn key(self, flags: u32) -> u32 {
        match self {
            Self::Flags => flags,
            Self::Type => flags & TYPE,
            Self::Level => flags & LEVEL,
            Self::Attributes => flags & ATTRIBUTES,
        }
    }
}

pub const TYPES: [&str; 16] = [
    "Ground",
    "DoorApproach",
    "DoorThreshold",
    "LadderLanding",
    "Ladder",
    "RopeEnd",
    "Rope",
    "Type38",
    "Drop",
    "EventArea",
    "Type50",
    "Water",
    "Type60",
    "Type68",
    "Type70",
    "Type78",
];
pub const ATTRIBUTE_BITS: [(u32, &str); 4] =
    [(0x80, "Attribute80"), (0x100, "Blocked"), (0x200, "DoorClosed"), (0x400, "DoorPassable")];

pub fn with_level(flags: u32, level: u32) -> u32 {
    flags & !LEVEL | level & LEVEL
}
pub fn with_type(flags: u32, kind: u32) -> u32 {
    flags & !TYPE | kind & TYPE
}
pub fn type_name(flags: u32) -> &'static str {
    TYPES[((flags & TYPE) >> 3) as usize]
}
pub fn attribute_names(flags: u32) -> impl Iterator<Item = &'static str> {
    ATTRIBUTE_BITS.into_iter().filter(move |(bit, _)| flags & bit != 0).map(|(_, name)| name)
}
pub fn weight_types_admitted(level: u32) -> impl Iterator<Item = u32> {
    (0u32..8).filter(move |w| w.saturating_sub(1) < level)
}
