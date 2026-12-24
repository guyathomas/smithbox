use std::ops::BitOr;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The kinds of resources. Each is one Rust type, so that a [`Pool`](super::Pool) can hold them by kind and name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum Kind {
    Texture,
    /// FLVER
    Model,
    /// HKX of a map or an object
    Collision,
    /// HKX, of the games from Bloodborne on
    HavokNavmesh,
    /// NVM, of the games before
    Navmesh,
}

impl Kind {
    pub(super) const COUNT: usize = 5;
    pub const ALL: [Self; Self::COUNT] =
        [Self::Texture, Self::Model, Self::Collision, Self::HavokNavmesh, Self::Navmesh];
}

/// What a pool can hold. The type also needs a loader: [`Loaders::with`](super::Loaders::with).
pub trait Resource: Send + Sync + 'static {
    const KIND: Kind;
}

/// Some of the [`Kind`]s, or by default all of them
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kinds(u8);

impl Kinds {
    pub const NONE: Self = Self(0);
    pub const ALL: Self = Self((1 << Kind::COUNT) - 1);

    pub const fn of(kind: Kind) -> Self {
        Self(1 << kind as u8)
    }

    pub fn contains(self, kind: Kind) -> bool {
        self.contains_all(Self::of(kind))
    }

    pub fn contains_all(self, others: Self) -> bool {
        others.0 & !self.0 == 0
    }
}

impl Default for Kinds {
    fn default() -> Self {
        Self::ALL
    }
}

impl From<Kind> for Kinds {
    fn from(kind: Kind) -> Self {
        Self::of(kind)
    }
}

impl<const N: usize> From<[Kind; N]> for Kinds {
    fn from(kinds: [Kind; N]) -> Self {
        kinds.into_iter().fold(Self::NONE, |all, kind| all | Self::of(kind))
    }
}

impl BitOr for Kinds {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// What a resource keeps besides what is drawn. More serves whoever needs less.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, TS)]
pub enum AccessLevel {
    /// Only what drawing needs, which is on the graphics card
    #[default]
    Drawing,
    /// The data of the file too, to look at or edit
    Full,
}
