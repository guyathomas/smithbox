use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::{env, fs, io};

/// The folder for settings, the project list and other data of the user, which the C# program uses too:
/// `%LocalAppData%\Smithbox\v3`, or what .NET takes for it on other systems.
pub struct AppData;

const VERSION: &str = "v3";

impl AppData {
    /// The first call copies the data of Smithbox 2, when version 3 was never started. `SMITHBOX_APP_DATA` names another
    /// folder, for tests.
    pub fn root() -> &'static Path {
        static ROOT: OnceLock<PathBuf> = OnceLock::new();
        ROOT.get_or_init(|| match env::var_os("SMITHBOX_APP_DATA").filter(|folder| !folder.is_empty()) {
            Some(folder) => folder.into(),
            None => create_root(&local_app_data().join("Smithbox")),
        })
    }

    pub fn configuration() -> PathBuf {
        Self::root().join("Configuration")
    }

    pub fn projects() -> PathBuf {
        Self::root().join("Projects")
    }
}

/// `AppDataFolder.CreateRoot`: the folders of Smithbox 2 are copied, not moved, so that it keeps working.
fn create_root(legacy: &Path) -> PathBuf {
    let root = legacy.join(VERSION);
    if !root.is_dir() {
        // Through another folder, so that a copy that is cut short isn't taken for a finished one
        let staging = legacy.join(format!("{VERSION}.copying"));
        if let Err(error) = copy_legacy(legacy, &staging).and_then(|()| fs::rename(&staging, &root)) {
            tracing::warn!("The settings of Smithbox 2 couldn't be copied: {error}");
            // If this fails too, the first write reports it
            let _ = fs::create_dir_all(&root);
        }
    }
    root
}

fn copy_legacy(legacy: &Path, staging: &Path) -> io::Result<()> {
    if staging.is_dir() {
        fs::remove_dir_all(staging)?;
    }
    fs::create_dir_all(staging)?;
    for entry in fs::read_dir(legacy)? {
        let entry = entry?;
        let name = entry.file_name();
        let skipped = name == VERSION || name.to_str() == Some("v3.copying") || name == "Crash Logs";
        if !skipped && entry.path().is_dir() {
            copy_folder(&entry.path(), &staging.join(name))?;
        }
    }
    Ok(())
}

fn copy_folder(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let (from, to) = {
            let entry = entry?;
            (entry.path(), to.join(entry.file_name()))
        };
        if from.is_dir() {
            copy_folder(&from, &to)?;
        } else {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// `Environment.SpecialFolder.LocalApplicationData`
#[cfg(windows)]
fn local_app_data() -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_LocalAppData, SHGetKnownFolderPath, KF_FLAG_DONT_VERIFY};

    // SAFETY: the function gives a text that ends in 0 and has to be freed
    let known = unsafe {
        SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DONT_VERIFY, None).ok().map(|text| {
            let folder = std::ffi::OsString::from_wide(text.as_wide());
            CoTaskMemFree(Some(text.as_ptr().cast()));
            PathBuf::from(folder)
        })
    };
    known.or_else(|| env::var_os("LOCALAPPDATA").map(PathBuf::from)).unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn local_app_data() -> PathBuf {
    env::home_dir().unwrap_or_default().join("Library/Application Support")
}

#[cfg(not(any(windows, target_os = "macos")))]
fn local_app_data() -> PathBuf {
    let xdg = env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|folder| folder.is_absolute());
    xdg.unwrap_or_else(|| env::home_dir().unwrap_or_default().join(".local/share"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_start_copies_the_older_folders() {
        let legacy = env::temp_dir().join(format!("sb-settings-legacy-{}", std::process::id()));
        for folder in ["Configuration/Deeper", "Crash Logs", "v3.copying/Old"] {
            fs::create_dir_all(legacy.join(folder)).unwrap();
        }
        fs::write(legacy.join("Configuration/Deeper/a.json"), "a").unwrap();
        fs::write(legacy.join("Crash Logs/log.txt"), "log").unwrap();
        fs::write(legacy.join("loose.txt"), "loose").unwrap();

        let root = create_root(&legacy);
        assert_eq!(root, legacy.join("v3"));
        assert_eq!(fs::read(root.join("Configuration/Deeper/a.json")).unwrap(), b"a");
        assert!(legacy.join("Configuration/Deeper/a.json").exists());
        for absent in ["Crash Logs", "loose.txt", "Old"] {
            assert!(!root.join(absent).exists(), "{absent}");
        }
        assert!(!legacy.join("v3.copying").exists());

        // Never again, or it would undo what the user did since
        fs::write(legacy.join("Configuration/Deeper/a.json"), "b").unwrap();
        create_root(&legacy);
        assert_eq!(fs::read(root.join("Configuration/Deeper/a.json")).unwrap(), b"a");
        fs::remove_dir_all(&legacy).unwrap();
    }

    #[test]
    fn the_first_start_without_an_older_version_makes_the_folder() {
        let legacy = env::temp_dir().join(format!("sb-settings-new-{}/Smithbox", std::process::id()));
        assert!(create_root(&legacy).is_dir());
        fs::remove_dir_all(legacy.parent().unwrap()).unwrap();
    }
}
