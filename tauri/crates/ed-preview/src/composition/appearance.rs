use std::collections::BTreeMap;

use sb_project::vfs::VfsPath;

/// Which body a character has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sex {
    Male,
    Female,
}

impl Sex {
    /// As in the names of part models: `hd_m_1000`.
    pub(super) const fn letter(self) -> char {
        match self {
            Self::Male => 'm',
            Self::Female => 'f',
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hand {
    Right,
    Left,
}

impl Hand {
    /// The bone of the character that holds a weapon.
    pub const fn node(self) -> &'static str {
        match self {
            Self::Right => "R_Weapon",
            Self::Left => "L_Weapon",
        }
    }
}

/// One of the models that a character is made of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterPart {
    /// In lower case.
    pub name: String,
    /// The hand that holds it, for a weapon. The others are skinned to the character.
    pub hand: Option<Hand>,
    /// The row of `EquipParamWeapon` of a weapon.
    pub weapon: Option<i32>,
    /// The binder it is in, if it isn't a part: the head of Demon's Souls, which is in the FaceGen files.
    pub container: Option<VfsPath>,
}

impl CharacterPart {
    /// Something that is worn.
    pub fn worn(name: impl Into<String>) -> Self {
        Self { name: name.into(), hand: None, weapon: None, container: None }
    }
}

/// More than any game has.
pub const MASK_COUNT: usize = 128;

/// Which groups of meshes are shown of what is worn, as armor covers what is under it. See
/// [`ModelFilter::masks`](sb_render::mesh_proxies::ModelFilter::masks).
pub type Masks = Vec<bool>;

/// What a character is made of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Appearance {
    pub parts: Vec<CharacterPart>,
    /// `None` shows all. They mean nothing for weapons.
    pub masks: Option<Masks>,
    /// The face model that the row of the head armor chose in place of the body's own, as Sekiro does for Wolf: `fc_m_0200`.
    pub head: Option<String>,
}

/// Where a character has a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Slot {
    Head,
    Body,
    Arms,
    Legs,
    RightHand,
    LeftHand,
}

impl Slot {
    pub const ALL: [Self; 6] = [Self::Head, Self::Body, Self::Arms, Self::Legs, Self::RightHand, Self::LeftHand];

    /// How the names of its models begin.
    pub(super) const fn prefix(self) -> &'static str {
        match self {
            Self::Head => "hd",
            Self::Body => "bd",
            Self::Arms => "am",
            Self::Legs => "lg",
            Self::RightHand | Self::LeftHand => "wp",
        }
    }

    pub const fn hand(self) -> Option<Hand> {
        match self {
            Self::RightHand => Some(Hand::Right),
            Self::LeftHand => Some(Hand::Left),
            _ => None,
        }
    }
}

/// Models that someone chose, rather than a row of `CharaInitParam`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loadout {
    pub sex: Sex,
    /// Slots without a model are empty.
    pub parts: BTreeMap<Slot, String>,
}

/// What a character of [`Characters::with_parts`](super::Characters::with_parts) wears.
#[derive(Debug, Clone, Copy)]
pub enum Outfit<'a> {
    Bare,
    /// Has to be for the same sex.
    Wears(&'a Appearance),
}
