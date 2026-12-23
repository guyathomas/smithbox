use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::OnceLock;

use sb_contract::{AppError, ProjectType, Result};
use sb_settings::settings::json;
use sb_settings::Assets;
use serde::Deserialize;

/// Of all the files read here.
const VERSION: i32 = 1;

/// A table that ships with the program, in a file for each game that has one. It is read once, when it is first asked for,
/// and shared by all threads.
pub(super) struct Shipped<T> {
    folder: &'static str,
    parse: fn(&str) -> Result<T>,
    tables: [OnceLock<Option<T>>; ProjectType::GAMES.len()],
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Header {
    version: i32,
}

impl<T> Shipped<T> {
    /// `folder` is one of the assets.
    pub const fn new(folder: &'static str, parse: fn(&str) -> Result<T>) -> Self {
        Self { folder, parse, tables: [const { OnceLock::new() }; ProjectType::GAMES.len()] }
    }

    pub fn of(&self, game: ProjectType) -> Option<&T> {
        let index = ProjectType::GAMES.iter().position(|other| *other == game)?;
        let read = || read(&Assets::path(self.folder).join(format!("{}.json", game.folder())), self.parse);
        self.tables.get(index)?.get_or_init(read).as_ref()
    }
}

/// `None` when there is no such file, and with a warning when it can't be used. The program works without it.
pub(super) fn read<T>(path: &Path, parse: fn(&str) -> Result<T>) -> Option<T> {
    let table = match fs::read(path) {
        Ok(data) => parse_supported(&json::decode(&data), parse),
        Err(error) if error.kind() == ErrorKind::NotFound => return None,
        Err(error) => Err(error.into()),
    };
    table.inspect_err(|error| tracing::warn!("{} isn't used: {error}", path.display())).ok()
}

pub(super) fn parse_supported<T>(text: &str, parse: fn(&str) -> Result<T>) -> Result<T> {
    let Header { version } = json::from_str(text)?;
    if version != VERSION {
        return Err(AppError::invalid(format!("it has version {version}, not {VERSION}")));
    }
    parse(text)
}
