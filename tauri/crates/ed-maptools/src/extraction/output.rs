//! Work in a private directory on the output volume. Cancellation or a failed
//! conversion must leave the files from an earlier extraction alone.
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use sb_contract::{AppError, Result};

/// A Windows junction can redirect the export just like a symbolic link.
fn unlinked(path: &Path) -> Result<Option<fs::Metadata>> {
    let metadata = match path.symlink_metadata() {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    #[cfg(windows)]
    let linked = std::os::windows::fs::MetadataExt::file_attributes(&metadata) & 0x400 != 0;
    #[cfg(not(windows))]
    let linked = metadata.is_symlink();
    if linked {
        return Err(AppError::invalid(format!("{} is a symbolic link or junction", path.display())));
    }
    Ok(Some(metadata))
}

pub(crate) struct Output {
    folder: PathBuf,
    scratch: PathBuf,
    paths: Vec<String>,
    keep: bool,
}

impl Drop for Output {
    fn drop(&mut self) {
        if !self.keep && unlinked(&self.folder).is_ok() && unlinked(&self.scratch).is_ok() {
            let _ = fs::remove_dir_all(&self.scratch);
        }
    }
}

impl Output {
    pub fn new(folder: &Path) -> Result<Self> {
        if !folder.is_absolute() {
            return Err(AppError::invalid("Choose an absolute output folder"));
        }
        fs::create_dir_all(folder)?;
        let folder = fs::canonicalize(folder)?;
        let scratch = folder.join(format!(".map-export-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&scratch)?;
        Ok(Self { scratch, folder, paths: Vec::new(), keep: false })
    }

    /// Only a sanitized file name or one under Textures. Texture names originate in models.
    pub fn create(&mut self, name: &str) -> Result<File> {
        let base = name.strip_prefix("Textures/").unwrap_or(name);
        if base.is_empty() || base.contains(['/', '\\', ':', '\0']) || matches!(base, "." | "..") {
            return Err(AppError::invalid("Invalid export file name"));
        }
        unlinked(&self.folder)?;
        unlinked(&self.scratch)?;
        if name.starts_with("Textures/") {
            let textures = self.scratch.join("Textures");
            unlinked(&textures)?;
            fs::create_dir_all(textures)?
        }
        let file = File::create_new(self.scratch.join(name))?;
        self.paths.push(name.to_owned());
        Ok(file)
    }

    pub fn commit(mut self, replace: bool) -> Result<()> {
        // Different projects and views can export into the same folder. Keep the
        // destination checks, publication and any rollback together.
        static PUBLISH: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
        let _guard = PUBLISH.lock();
        let textures = self.folder.join("Textures");
        let has_textures = self.paths.iter().any(|s| s.starts_with("Textures/"));
        let check_folders = || -> Result<()> {
            unlinked(&self.folder)?;
            unlinked(&self.scratch)?;
            if has_textures {
                unlinked(&textures)?;
                unlinked(&self.scratch.join("Textures"))?;
            }
            Ok(())
        };
        check_folders()?;
        for path in &self.paths {
            let target = self.folder.join(path);
            unlinked(&self.scratch.join(path))?;
            if unlinked(&target)?.is_some_and(|meta| !replace || !meta.is_file()) {
                return Err(AppError::conflict(format!("{} already exists", target.display())));
            }
        }
        // A rejected conflict must not create any output directories.
        if has_textures {
            fs::create_dir_all(&textures)?;
        }
        // Place textures and MTL before the OBJ which refers to them.
        let mut published = Vec::new();
        let mut originals = Vec::new();
        let result = (|| -> Result<()> {
            for (i, path) in self.paths.iter().enumerate().rev() {
                let dest = self.folder.join(path);
                check_folders()?;
                if replace && unlinked(&dest)?.is_some_and(|meta| meta.is_file()) {
                    let backup = self.scratch.join(format!("original-{i}"));
                    fs::rename(&dest, &backup)?;
                    originals.push((backup, dest.clone()));
                }
                let source = self.scratch.join(path);
                // No-clobber in the face of a second export that just published this name.
                if let Err(error) = fs::hard_link(&source, &dest) {
                    if error.kind() == std::io::ErrorKind::AlreadyExists {
                        return Err(error.into());
                    }
                    // Some external drives do not have hard links.
                    let mut input = File::open(&source)?;
                    let mut out = File::create_new(&dest)?;
                    published.push(dest);
                    std::io::copy(&mut input, &mut out)?;
                } else {
                    published.push(dest)
                }
            }
            Ok(())
        })();
        if let Err(error) = result {
            // A folder that was redirected during publication must never be followed by rollback.
            if let Err(changed) = check_folders() {
                self.keep = true;
                return Err(AppError::conflict(format!(
                    "{error}. {changed}. Previous files retained in {}",
                    self.scratch.display()
                )));
            }
            for dest in published.into_iter().rev() {
                if unlinked(&dest).is_err() || fs::remove_file(dest).is_err() {
                    self.keep = true;
                }
            }
            for (original, dest) in originals.into_iter().rev() {
                if !matches!(unlinked(&dest), Ok(None)) || fs::rename(original, &dest).is_err() {
                    self.keep = true
                }
            }
            if self.keep {
                return Err(AppError::conflict(format!(
                    "{error}. Previous files retained in {}",
                    self.scratch.display()
                )));
            }
            return Err(error);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn concurrent_replacements_publish_matching_files() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let ready = std::sync::Barrier::new(4);
        std::thread::scope(|pool| {
            for n in 0..4 {
                let mut output = Output::new(&dir).unwrap();
                for name in ["map.obj", "map.mtl", "Textures/a.dds"] {
                    output.create(name).unwrap().write_all(&[n]).unwrap();
                }
                let ready = &ready;
                pool.spawn(move || {
                    ready.wait();
                    output.commit(true).unwrap()
                });
            }
        });
        let mesh = fs::read(dir.join("map.obj")).unwrap();
        for name in ["map.mtl", "Textures/a.dds"] {
            assert_eq!(fs::read(dir.join(name)).unwrap(), mesh);
        }
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn cancellation_and_conflict_preserve_an_earlier_export() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let start = || {
            let mut output = Output::new(&dir).unwrap();
            output.create("map.obj").unwrap().write_all(b"mesh").unwrap();
            output.create("Textures/a.dds").unwrap().write_all(b"texture").unwrap();
            assert!(output.create("Textures/../../outside").is_err());
            output
        };
        drop(start());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::write(dir.join("map.obj"), b"old").unwrap();
        assert!(start().commit(false).is_err());
        assert_eq!(fs::read(dir.join("map.obj")).unwrap(), b"old");
        assert!(!dir.join("Textures").exists());
        start().commit(true).unwrap();
        assert_eq!(fs::read(dir.join("map.obj")).unwrap(), b"mesh");
        assert_eq!(fs::read(dir.join("Textures/a.dds")).unwrap(), b"texture");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_interrupted_publish_restores_every_original() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let mut output = Output::new(&dir).unwrap();
        fs::create_dir(dir.join("Textures")).unwrap();
        let paths = ["map.obj", "Textures/a.dds", "map.mtl"];
        for path in paths {
            fs::write(dir.join(path), b"original").unwrap();
            output.create(path).unwrap().write_all(b"new").unwrap();
        }
        // Force the final link and copy to fail after both dependencies were published.
        fs::rename(output.scratch.join("map.obj"), output.scratch.join("missing")).unwrap();
        assert!(output.commit(true).is_err());
        for path in paths {
            assert_eq!(fs::read(dir.join(path)).unwrap(), b"original");
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn replacement_never_follows_a_textures_junction() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let mut output = Output::new(&dir).unwrap();
        fs::create_dir(dir.join("originals")).unwrap();
        fs::write(dir.join("originals/a.dds"), b"unrelated").unwrap();
        let linked = std::process::Command::new("cmd.exe")
            .current_dir(&dir)
            .args(["/d", "/c", "mklink", "/j", "Textures", "originals"])
            .status()
            .unwrap();
        assert!(linked.success());
        output.create("Textures/a.dds").unwrap().write_all(b"new").unwrap();
        assert!(output.commit(true).is_err());
        assert_eq!(fs::read(dir.join("originals/a.dds")).unwrap(), b"unrelated");
        fs::remove_dir(dir.join("Textures")).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn private_textures_cannot_be_redirected_to_an_unrelated_folder() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let mut output = Output::new(&dir).unwrap();
        let originals = dir.join("originals");
        fs::create_dir(&originals).unwrap();
        std::os::unix::fs::symlink(&originals, output.scratch.join("Textures")).unwrap();
        assert!(output.create("Textures/a.dds").is_err());
        drop(output);
        assert!(originals.exists() && !originals.join("a.dds").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn replacement_never_follows_symbolic_links() {
        use std::os::unix::fs::symlink;
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let mut output = Output::new(&dir).unwrap();
        let originals = dir.join("originals");
        fs::create_dir(&originals).unwrap();
        fs::write(originals.join("a.dds"), b"unrelated").unwrap();
        symlink(&originals, dir.join("Textures")).unwrap();
        output.create("Textures/a.dds").unwrap().write_all(b"new").unwrap();
        assert!(output.commit(true).is_err());
        let mut output = Output::new(&dir).unwrap();
        symlink(originals.join("a.dds"), dir.join("map.obj")).unwrap();
        output.create("map.obj").unwrap().write_all(b"new").unwrap();
        assert!(output.commit(true).is_err());
        assert!(dir.join("map.obj").is_symlink());
        assert_eq!(fs::read(originals.join("a.dds")).unwrap(), b"unrelated");
        fs::remove_dir_all(dir).unwrap();
    }
}
