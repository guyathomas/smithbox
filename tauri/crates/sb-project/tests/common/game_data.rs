//! The optional game list used by the editor integration tests and Smithbox.Tests/GameData/GameDataSource.cs.

use std::path::{Path, PathBuf};

use sb_contract::ProjectType;
use sb_project::project_model::supports;

/// Each test removes its own output on drop. Never reuse a leftover folder from an earlier process.
pub fn scratch(editor: &str, name: &str) -> PathBuf {
    let prefix = format!("smithbox-{editor}-{}-{name}", std::process::id());
    let root = std::env::temp_dir();
    for index in 0.. {
        let folder = root.join(format!("{prefix}-{index}"));
        match std::fs::create_dir(&folder) {
            Ok(()) => return folder,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => panic!("{}: {error}", folder.display()),
        }
    }
    unreachable!()
}

pub fn installed(editor: &str) -> Vec<(ProjectType, PathBuf)> {
    let file = PathBuf::from(std::env::var_os("SMITHBOX_GAME_DATA").expect("Set SMITHBOX_GAME_DATA to a game list"));
    // C# resolves a relative list from the repository root. Also accept the old Rust crate-relative location.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3).unwrap();
    let file = if file.is_relative() && root.join(&file).is_file() { root.join(file) } else { file };
    let list = std::fs::read(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
    locations(editor, &list).unwrap_or_else(|reason| panic!("{}: {reason}", file.display()))
}

/// Accept C# lists and the original Rust examples. A drive letter or an equals sign can be part of the path.
pub fn entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start_matches('\u{feff}').trim();
    if line.starts_with(['#', ';']) || line.starts_with("//") {
        return None;
    }
    let (id, folder) = line.split_once([':', '='])?;
    let folder = folder.trim().trim_matches('"').trim();
    (!id.trim().is_empty() && !folder.is_empty()).then_some((id.trim(), folder))
}

pub fn locations(editor: &str, bytes: &[u8]) -> Result<Vec<(ProjectType, PathBuf)>, String> {
    let list = sb_settings::settings::json::decode(bytes);
    let mut games = Vec::new();
    for (id, folder) in list.lines().filter_map(entry) {
        let Some(game) = ProjectType::GAMES.into_iter().find(|game| id.eq_ignore_ascii_case(game.folder())) else {
            eprintln!("Skipping unknown game {id}");
            continue;
        };
        if !supports(editor, game) {
            eprintln!("Skipping {id}, which does not use {editor}");
            continue;
        }
        let path = PathBuf::from(folder);
        if !path.is_dir() {
            eprintln!("Skipping {id}, missing directory {}", path.display());
            continue;
        }
        games.push((game, path));
    }
    if games.is_empty() {
        return Err(format!("SMITHBOX_GAME_DATA has no installed game folders for {editor}"));
    }
    Ok(games)
}
