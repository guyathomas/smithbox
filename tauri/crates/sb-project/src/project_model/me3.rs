//! Profiles for Mod Engine 3, and starting the game with one: `ModEngineHandler.cs`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, thread};

use sb_contract::{AppError, Descriptor, ErrorCode, InFile, ProjectType, Result};
use sb_settings::settings::{write_file, ProjectSettings};

use super::{names, registry};
use crate::vfs::Text;

/// What ME3 calls the game, if it can start it.
fn game_name(project_type: ProjectType) -> Option<&'static str> {
    Some(match project_type {
        ProjectType::DS3 => "ds3",
        ProjectType::SDT => "sdt",
        ProjectType::ER => "er",
        ProjectType::AC6 => "ac6",
        ProjectType::NR => "nr",
        _ => return None,
    })
}

pub fn is_supported(project_type: ProjectType) -> bool {
    game_name(project_type).is_some()
}

fn profile_name(descriptor: &Descriptor) -> String {
    format!("{}-{}", names::to_file_name(descriptor.project_name.trim()), descriptor.project_guid)
}

fn profile_folder<'a>(settings: &'a ProjectSettings, text: &Text) -> Result<&'a Path> {
    let folder = Path::new(&settings.Project_ME3_Profile_Directory);
    match !folder.as_os_str().is_empty() && folder.is_dir() {
        true => Ok(folder),
        false => Err(AppError::new(ErrorCode::Refused, text("PROJECT_Util_ME3_Profile_Missing", &[]))),
    }
}

/// The project's profile. It is found by the project's id, so also after the project was renamed.
pub fn find_profile(descriptor: &Descriptor, settings: &ProjectSettings) -> Option<PathBuf> {
    let folder = Path::new(&settings.Project_ME3_Profile_Directory);
    if folder.as_os_str().is_empty() {
        return None;
    }
    let exact = folder.join(format!("{}.me3", profile_name(descriptor)));
    if exact.is_file() {
        return Some(exact);
    }
    let end = format!("-{}.me3", descriptor.project_guid).to_ascii_lowercase();
    let files = fs::read_dir(folder).ok()?.flatten().map(|entry| entry.path());
    let mut profiles: Vec<_> = files
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
            name.ends_with(&end) && path.is_file()
        })
        .collect();
    profiles.sort();
    profiles.into_iter().next()
}

/// Writes the profile, over the one with that name. Returns where.
pub fn create_profile(descriptor: &Descriptor, settings: &ProjectSettings, text: &Text) -> Result<PathBuf> {
    let folder = profile_folder(settings, text)?;
    let game = game_name(descriptor.project_type)
        .ok_or_else(|| AppError::unsupported(format!("ME3 can't start {}", descriptor.project_type)))?;
    let name = profile_name(descriptor);
    // A quotation mark can't be in a path on Windows, but elsewhere it would end the text
    let source = descriptor.project_path.replace('\\', "/").replace('"', "\\\"");
    let profile = format!(
        "profileVersion = \"v1\"\r\nnatives = []\r\n\r\n[[packages]] \r\nid = \"{name}\" \r\nsource = \"{source}\" \r\n\r\n\
         [[supports]]\r\ngame = \"{game}\"\r\n"
    );
    let file = folder.join(format!("{name}.me3"));
    write_file(&file, profile.as_bytes()).map_err(|error| AppError {
        message: text("PROJECT_Util_ME3_Create_Profile_FAIL", &[&file.display().to_string()]),
        ..error.clone().with_details(error.message)
    })?;
    Ok(file)
}

/// The program: where `PATH` says, else where its installer puts it.
pub fn find_program() -> Option<PathBuf> {
    // Its installer changes the PATH of the user, which a program that was already running doesn't see
    let saved = [
        registry::user_value("Environment", "Path"),
        registry::machine_value(r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment", "Path"),
    ];
    let paths = env::var_os("PATH").into_iter().chain(saved.into_iter().flatten().map(OsString::from));
    let folders: Vec<PathBuf> = paths.flat_map(|path| env::split_paths(&path).collect::<Vec<_>>()).collect();
    let installed = env::var_os("LOCALAPPDATA").filter(|_| cfg!(windows));
    let installed = installed.map(|data| {
        ["Programs", "garyttierney", "me3", "bin"].iter().fold(PathBuf::from(data), |path, part| path.join(part))
    });
    find_program_in(folders.into_iter().chain(installed))
}

fn find_program_in(folders: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    let name = format!("me3{}", env::consts::EXE_SUFFIX);
    // An empty part of PATH would be the folder the program runs in
    let folders = folders.into_iter().filter(|folder| folder.is_absolute());
    folders.map(|folder| folder.join(&name)).find(|program| program.is_file())
}

/// Starts the game with the project's profile and doesn't wait for it.
pub fn launch(descriptor: &Descriptor, settings: &ProjectSettings, text: &Text) -> Result<()> {
    let folder = profile_folder(settings, text)?;
    let refused = |key, arguments: &[&str]| AppError::new(ErrorCode::Refused, text(key, arguments));
    let profile = find_profile(descriptor, settings)
        .ok_or_else(|| refused("PROJECT_Util_ME3_Find_Profile_FAIL", &[&folder.display().to_string()]))?;

    let chosen = settings.Project_ME3_Executable_Path.trim().trim_matches('"');
    let program = match chosen {
        "" => find_program().ok_or_else(|| refused("PROJECT_Util_ME3_Exe_Missing", &[]))?,
        // Another one would be a surprise
        chosen if !Path::new(chosen).is_file() => {
            return Err(refused("PROJECT_Util_ME3_Exe_Setting_Missing", &[chosen]));
        }
        chosen => chosen.into(),
    };

    let failed = |error: AppError| AppError {
        message: text("PROJECT_Util_ME3_Launch_FAIL", &[&profile.display().to_string()]),
        ..error.clone().with_details(error.message)
    };
    let mut command = Command::new(&program);
    command.args(["launch", "--profile"]).arg(std::path::absolute(&profile).unwrap_or_else(|_| profile.clone()));
    command.current_dir(folder);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(&mut command, CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().in_file(&program).map_err(failed)?;
    // Someone has to wait for it, or on Linux and macOS it stays in the list of processes
    thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_complete_folders_are_searched() {
        let folder = env::temp_dir().join(format!("sb-project-me3-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let program = folder.join(format!("me3{}", env::consts::EXE_SUFFIX));
        fs::write(&program, "").unwrap();
        assert_eq!(find_program_in([PathBuf::new(), "somewhere".into(), folder.clone()]), Some(program));
        assert_eq!(find_program_in([PathBuf::new()]), None);
        fs::remove_dir_all(folder).unwrap();
    }
}
