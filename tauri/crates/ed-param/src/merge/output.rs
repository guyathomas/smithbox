//! One reviewed external export destination. The selected path, its resolved
//! parent and the file at that name must still match when the user confirms.
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Component, Path, PathBuf},
};

use sb_contract::{AppError, InFile, Result};
use sb_settings::{FileIdentity, FileStamp, Localization};
use sha2::{Digest, Sha256};

pub(super) fn changed(words: &Localization) -> AppError {
    AppError::conflict(words.get("PARAM_Merge_Output_Changed"))
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Target {
    pub selected: PathBuf,
    pub resolved: PathBuf,
    ancestor: PathBuf,
    identity: FileIdentity,
    stamp: Option<FileStamp>,
    contents: Option<[u8; 32]>,
}

fn directory(path: &Path) -> Result<FileIdentity> {
    let meta = path.metadata().in_file(path)?;
    if !meta.is_dir() {
        return Err(io::Error::from(io::ErrorKind::NotADirectory)).in_file(path);
    }
    FileIdentity::at(path, &meta).in_file(path)
}

fn digest(path: &Path, stamp: &FileStamp, words: &Localization) -> Result<[u8; 32]> {
    let mut file = File::open(path).in_file(path)?;
    let mut hash = Sha256::new();
    let mut buf = [0; 64 * 1024];
    loop {
        let n = file.read(&mut buf).in_file(path)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    if &FileStamp::of(&file).in_file(path)? != stamp {
        return Err(changed(words));
    }
    Ok(hash.finalize().into())
}

impl Target {
    pub fn at(path: &Path, words: &Localization) -> Result<Self> {
        if path.as_os_str().is_empty() {
            return Err(AppError::invalid(words.get("PARAM_AutoMerge_Error_Missing_Regulation_Output_Path")));
        }
        let selected = std::path::absolute(path).in_file(path)?;
        let mut parent = selected.parent().ok_or_else(|| changed(words))?;
        loop {
            match parent.symlink_metadata() {
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    parent = parent.parent().ok_or_else(|| changed(words))?;
                }
                result => {
                    result.in_file(parent)?;
                    break;
                }
            }
        }
        let ancestor = parent.canonicalize().in_file(parent)?;
        let identity = directory(&ancestor)?;
        let suffix = selected.strip_prefix(parent).map_err(|_| changed(words))?;
        if suffix.components().any(|part| !matches!(part, Component::Normal(_))) {
            return Err(AppError::invalid(words.format("EDITOR_Invalid_File_Name", &[&path.display().to_string()])));
        }
        let resolved = ancestor.join(suffix);
        let stamp = match resolved.symlink_metadata() {
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            result => {
                let meta = result.in_file(&resolved)?;
                #[cfg(windows)]
                let linked = std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0;
                #[cfg(not(windows))]
                let linked = meta.is_symlink();
                if linked || !meta.is_file() {
                    return Err(AppError::invalid(words.get("PARAM_Merge_Ordinary_File")));
                }
                Some(FileStamp::at(&resolved, &meta).in_file(&resolved)?)
            }
        };
        // Even a high-resolution change time can repeat for two writes. Bind
        // overwrite approval to the bytes that were present at review time.
        let contents = stamp.as_ref().map(|stamp| digest(&resolved, stamp, words)).transpose()?;
        Ok(Self { selected, resolved, ancestor, identity, stamp, contents })
    }

    pub fn exists(&self) -> bool {
        self.stamp.is_some()
    }

    pub fn check(&self, words: &Localization) -> Result<()> {
        if Self::at(&self.selected, words).is_ok_and(|now| now == *self) {
            return Ok(());
        }
        Err(changed(words))
    }

    /// Review does not create a new folder. Once the user exports, bind any
    /// missing suffix to the exact directory where the temporary file will live.
    pub fn prepare(self, words: &Localization) -> Result<Self> {
        self.check(words)?;
        let parent = self.resolved.parent().ok_or_else(|| changed(words))?;
        if parent == self.ancestor {
            return Ok(self);
        }
        fs::create_dir_all(parent).in_file(parent)?;
        let now = Self::at(&self.selected, words)?;
        if now.resolved != self.resolved || now.exists() || directory(&self.ancestor)? != self.identity {
            return Err(changed(words));
        }
        Ok(now)
    }
}

#[test]
fn a_review_rejects_different_bytes_even_if_the_stamps_match() {
    use std::io::Write;

    let words = Localization::default();
    let path = std::env::temp_dir().join(format!("param-merge-review-{}.bin", std::process::id()));
    File::create_new(&path).unwrap().write_all(b"before").unwrap();
    let mut reviewed = Target::at(&path, &words).unwrap();
    reviewed.check(&words).unwrap();
    fs::write(&path, b"edited").unwrap();
    // Model an in-place edit in the same filesystem clock tick, regardless of
    // how fast this machine runs or how precise its timestamps appear to be.
    reviewed.stamp = Target::at(&path, &words).unwrap().stamp;
    let result = reviewed.check(&words);
    fs::remove_file(path).unwrap();
    assert_eq!(result.unwrap_err().code, sb_contract::ErrorCode::Conflict);
}
