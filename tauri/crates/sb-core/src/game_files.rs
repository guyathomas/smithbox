//! Read-only checks of the files an editor would supply for a game reload.
//! No game connection is made. Only metadata and validation results cross the UI boundary.
use sb_contract::{ProjectType, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, TS)]
pub enum GameFileSource {
    Selected,
    Container,
    Modified,
    Vanilla,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct CheckGameFiles {
    pub view: u32,
    pub source: GameFileSource,
}

#[derive(Debug, Serialize, TS)]
pub struct GameFileCheck {
    /// Game-facing name, or the file and its binder ID.
    pub name: String,
    /// File in the game's virtual file system.
    pub path: String,
    pub modified: bool,
    pub bytes: Option<usize>,
    pub error: Option<String>,
    /// Inclusive entry IDs of an FMG. An empty one has no range.
    pub range: Option<(i32, i32)>,
}

impl GameFileCheck {
    /// Record one failure without hiding the other files that could be written.
    pub fn new(name: String, path: String, modified: bool, size: Result<usize>) -> Self {
        let (bytes, error) = match size {
            Ok(n) => (Some(n), None),
            Err(e) => (None, Some(e.message)),
        };
        Self { name, path, modified, bytes, error, range: None }
    }
}

#[derive(Debug, Serialize, TS)]
pub struct GameFileChecks {
    pub game: String,
    /// Whether the C# source has a profile for this game.
    pub supported: bool,
    pub files: Vec<GameFileCheck>,
}

impl GameFileChecks {
    pub fn new(game: ProjectType, supported: bool) -> Self {
        Self { game: game.to_string(), supported, files: Vec::new() }
    }
}
