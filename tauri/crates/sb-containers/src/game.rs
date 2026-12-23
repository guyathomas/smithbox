use crate::bhd5;
use serde::{Deserialize, Serialize};

/// The games Smithbox knows. Serialized by the names the C# program uses in project files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Game {
    /// Demon's Souls
    Des,
    /// Dark Souls: Prepare to Die
    Ds1,
    /// Dark Souls: Remastered
    Ds1r,
    /// Dark Souls II: Scholar of the First Sin
    Ds2s,
    /// Dark Souls III
    Ds3,
    /// Bloodborne
    Bb,
    /// Sekiro: Shadows Die Twice
    Sdt,
    /// Elden Ring
    Er,
    /// Armored Core VI: Fires of Rubicon
    Ac6,
    /// Dark Souls II
    Ds2,
    /// Elden Ring: Nightreign
    Nr,
    /// The Duskbloods: Network Test
    #[serde(rename = "DB_NT")]
    DbNt,
    /// The Duskbloods
    Db,
}

impl Game {
    pub const ALL: [Self; 13] = [
        Self::Des,
        Self::Ds1,
        Self::Ds1r,
        Self::Ds2s,
        Self::Ds3,
        Self::Bb,
        Self::Sdt,
        Self::Er,
        Self::Ac6,
        Self::Ds2,
        Self::Nr,
        Self::DbNt,
        Self::Db,
    ];

    /// The layout of the game's archive headers, or None when it has no BHD5 archives Smithbox can read.
    pub fn bhd_game(self) -> Option<bhd5::Game> {
        match self {
            Self::Ds1 | Self::Ds1r => Some(bhd5::Game::DarkSouls1),
            Self::Ds2 | Self::Ds2s => Some(bhd5::Game::DarkSouls2),
            Self::Ds3 | Self::Sdt => Some(bhd5::Game::DarkSouls3),
            Self::Er | Self::Ac6 | Self::Nr => Some(bhd5::Game::EldenRing),
            Self::Bb | Self::Des | Self::DbNt | Self::Db => None,
        }
    }
}
