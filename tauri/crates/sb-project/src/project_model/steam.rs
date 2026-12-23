//! Finds Steam and the games it has installed: `SteamUtils.cs`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::{env, fs};

use sb_contract::ProjectType;

use super::registry;

/// The number of the game at Steam, and its program from the game's folder on. The games without a PC version have none.
fn steam_game(project_type: ProjectType) -> Option<(u32, &'static [&'static str])> {
    Some(match project_type {
        ProjectType::DS1 => (211420, &["DATA", "DARKSOULS.exe"]),
        ProjectType::DS1R => (570940, &["DarkSoulsRemastered.exe"]),
        ProjectType::DS2 => (236430, &["Game", "DarkSoulsII.exe"]),
        ProjectType::DS2S => (335300, &["Game", "DarkSoulsII.exe"]),
        ProjectType::DS3 => (374320, &["Game", "DarkSoulsIII.exe"]),
        ProjectType::SDT => (814380, &["sekiro.exe"]),
        ProjectType::ER => (1245620, &["Game", "eldenring.exe"]),
        ProjectType::AC6 => (1888160, &["Game", "armoredcore6.exe"]),
        ProjectType::NR => (2622380, &["Game", "nightreign.exe"]),
        _ => return None,
    })
}

/// The program that is in the game's folder.
pub(super) fn game_program(project_type: ProjectType) -> Option<&'static str> {
    steam_game(project_type)?.1.last().copied()
}

/// The games that Steam has installed with their data folders, in the order of [`ProjectType::GAMES`].
pub fn detect_games() -> Vec<(ProjectType, PathBuf)> {
    let Some(steam) = steam_folder() else { return Vec::new() };
    let libraries = libraries(&steam);
    let games = ProjectType::GAMES.into_iter();
    games.filter_map(|game| Some((game, find_in(&libraries, game)?))).collect()
}

/// The data folder of one game, if Steam has it.
pub fn find_game(project_type: ProjectType) -> Option<PathBuf> {
    find_in(&libraries(&steam_folder()?), project_type)
}

fn steam_folder() -> Option<PathBuf> {
    if cfg!(windows) {
        return registry::machine_value(r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath").map(PathBuf::from);
    }
    let home = PathBuf::from(env::var_os("HOME").filter(|home| !home.is_empty())?);
    let folders: &[&str] = match cfg!(target_os = "macos") {
        true => &["Library/Application Support/Steam"],
        false => &[".steam/steam", ".local/share/Steam", ".steam/root"],
    };
    folders.iter().map(|folder| home.join(folder)).find(|folder| folder.is_dir())
}

/// The folders on all drives that Steam puts games in.
fn libraries(steam: &Path) -> Vec<PathBuf> {
    let list = read(&steam.join("steamapps").join("libraryfolders.vdf"));
    let others = values(&list, "path").map(|path| PathBuf::from(path.replace(r"\\", r"\")));
    let mut seen = HashSet::new();
    [steam.to_owned()].into_iter().chain(others).filter(|folder| seen.insert(folder.clone())).collect()
}

fn find_in(libraries: &[PathBuf], project_type: ProjectType) -> Option<PathBuf> {
    let (id, program) = steam_game(project_type)?;
    libraries.iter().find_map(|library| {
        let apps = library.join("steamapps");
        let manifest = read(&apps.join(format!("appmanifest_{id}.acf")));
        let folder = values(&manifest, "installdir").next()?;
        let mut path = apps.join("common").join(folder);
        path.extend(program);
        path.is_file().then(|| path.parent().map(Path::to_owned))?
    })
}

/// Empty when there is no such file.
fn read(path: &Path) -> String {
    fs::read(path).map(|data| String::from_utf8_lossy(&data).into_owned()).unwrap_or_default()
}

/// The values of a key in a file of Steam, which has one `"key" "value"` in a line.
fn values<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    text.lines().filter_map(move |line| {
        let mut parts = line.trim().split('"').skip(1);
        (parts.next()? == key).then_some(())?;
        parts.nth(1)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_are_found_in_every_library() {
        let base = env::temp_dir().join(format!("sb-project-steam-{}", std::process::id()));
        let put = |path: &str, text: &str| {
            let file = base.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        };
        let other = base.join("other").display().to_string();
        put(
            "steam/steamapps/libraryfolders.vdf",
            &format!(
                "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"D:\\\\Games\"\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{other}\"\n\t}}\n}}"
            ),
        );
        put("steam/steamapps/appmanifest_1245620.acf", "\"AppState\"\n{\n\t\"installdir\"\t\t\"ELDEN RING\"\n}");
        put("steam/steamapps/common/ELDEN RING/Game/eldenring.exe", "");
        // Its program is gone
        put("steam/steamapps/appmanifest_374320.acf", "\"installdir\"\t\t\"DARK SOULS III\"");
        put("other/steamapps/appmanifest_814380.acf", "  \"installdir\"  \"Sekiro\"");
        put("other/steamapps/common/Sekiro/sekiro.exe", "");

        let libraries = libraries(&base.join("steam"));
        assert_eq!(libraries[1..], [PathBuf::from(r"D:\Games"), PathBuf::from(&other)]);
        let find = |game| find_in(&libraries, game);
        assert_eq!(find(ProjectType::ER), Some(base.join("steam/steamapps/common/ELDEN RING/Game")));
        assert_eq!(find(ProjectType::SDT), Some(base.join("other/steamapps/common/Sekiro")));
        for missing in [ProjectType::DS3, ProjectType::BB, ProjectType::Undefined] {
            assert_eq!(find(missing), None);
        }
        fs::remove_dir_all(base).unwrap();
    }
}
