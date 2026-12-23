use crate::{bhd5, path_hash::normalized_units};
use sb_io::encoding::to_lower_invariant;
use std::collections::HashMap;

/// Finds the paths of files in BHD5 archives, which only have the hashes. Made from a list of the known paths.
#[derive(Debug, Clone)]
pub struct BhdDictionary {
    hashes: HashMap<u64, String>,
    game: bhd5::Game,
}

impl BhdDictionary {
    /// The dictionary has a path on every line; empty lines and those starting with `#` are skipped.
    pub fn new(dictionary: &str, game: bhd5::Game) -> Self {
        let hashes = dictionary
            .split(['\r', '\n'])
            .filter(|line| !line.starts_with('#'))
            .map(str::trim)
            .filter(|path| !path.is_empty())
            .map(|path| (compute_hash(path, game), path.to_owned()))
            .collect();
        Self { hashes, game }
    }

    /// Hashes a path as the game's archives do.
    pub fn compute_hash(path: &str, game: bhd5::Game) -> u64 {
        compute_hash(path, game)
    }

    pub fn hash(&self, path: &str) -> u64 {
        compute_hash(path, self.game)
    }

    pub fn path(&self, hash: u64) -> Option<&str> {
        self.hashes.get(&hash).map(String::as_str)
    }
}

fn compute_hash(path: &str, game: bhd5::Game) -> u64 {
    let path = to_lower_invariant(path.trim());
    let units = normalized_units(&path);
    if game >= bhd5::Game::EldenRing {
        units.fold(0u64, |hash, unit| hash.wrapping_mul(0x85).wrapping_add(unit.into()))
    } else {
        units.fold(0u32, |hash, unit| hash.wrapping_mul(37).wrapping_add(unit.into())).into()
    }
}
