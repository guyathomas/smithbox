//! How the game files a navmesh binder's files. The binder ID gives the set and the quarter, not the file name, and any
//! ID outside these ranges isn't registered. The map part of the name isn't read.

use std::fmt;
use std::ops::Range;

/// What a file of a navmesh binder is to the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinderKind {
    N,
    O,
    /// A quarter (0 to 3) of a model's n mesh.
    Quarter(u8),
}

impl BinderKind {
    /// What the game takes a binder ID for, or `None` when it ignores the file.
    pub fn of_id(id: i32) -> Option<Self> {
        match id {
            10_000..20_000 => Some(Self::N),
            20_000..30_000 => Some(Self::O),
            40_000..44_000 => Some(Self::Quarter(((id - 40_000) / 1_000) as u8)),
            _ => None,
        }
    }

    /// What a file name says it is, or `None` for a name the game wouldn't file.
    pub fn of_name(name: &str) -> Option<Self> {
        match *name.as_bytes() {
            [b'n', ..] => Some(Self::N),
            [b'o', ..] => Some(Self::O),
            [b'q', .., b'_', quarter @ b'0'..=b'3'] => Some(Self::Quarter(quarter - b'0')),
            _ => None,
        }
    }

    /// The IDs a file of this kind can have.
    pub fn ids(self) -> Range<i32> {
        match self {
            Self::N => 10_000..20_000,
            Self::O => 20_000..30_000,
            Self::Quarter(quarter) => {
                let first = 40_000 + 1_000 * i32::from(quarter);
                first..first + 1_000
            }
        }
    }
}

impl fmt::Display for BinderKind {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::N => write!(f, "n"),
            Self::O => write!(f, "o"),
            Self::Quarter(quarter) => write!(f, "q{quarter}"),
        }
    }
}

/// The ModelID the game reads from a file name: the 6 digits at characters 13 to 18 when the name is at least 19 long, the
/// 4 at characters 1 to 4 when it is 6 to 18 long, else 0. `None` when those characters aren't digits.
pub fn model_id_of_name(name: &str) -> Option<i32> {
    let digits = match name.len() {
        19.. => 13..19,
        6.. => 1..5,
        _ => return Some(0),
    };
    let digits = &name.as_bytes()[digits];
    digits.iter().try_fold(0, |id, digit| digit.is_ascii_digit().then(|| id * 10 + i32::from(digit - b'0')))
}

/// A map's packed ID as the game compares them (AA << 24 | BB << 16 | CC << 8 | DD), or `None` for a name not of the form
/// mAA_BB_CC_DD.
pub fn packed_map_id(map_id: &str) -> Option<u32> {
    let bytes = map_id.as_bytes();
    if bytes.len() != 12 || bytes[0] != b'm' {
        return None;
    }
    bytes[1..].chunks(3).try_fold(0, |packed, part| match *part {
        [tens @ b'0'..=b'9', ones @ b'0'..=b'9'] | [tens @ b'0'..=b'9', ones @ b'0'..=b'9', b'_'] => {
            Some(packed << 8 | u32::from((tens - b'0') * 10 + ones - b'0'))
        }
        _ => None,
    })
}
