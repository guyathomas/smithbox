//! Only loose files beneath the project root belong in a mod. Never follow links or include a game fallback.
use super::rules::{self, Pattern, Reason};
use sb_contract::{AppError, ErrorCode, InFile, Result};
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::VfsPath;
use sb_settings::settings::FileStamp;
use serde::{Serialize, Serializer};
use std::{
    collections::HashSet,
    fs::{self, Metadata},
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
    time::SystemTime,
};
use ts_rs::TS;

pub(super) fn as_text<S: Serializer>(size: &u64, out: S) -> Result<S::Ok, S::Error> {
    out.collect_str(size)
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct ReleaseEntry {
    pub relative_path: String,
    pub file_count: usize,
    #[serde(serialize_with = "as_text")]
    #[ts(type = "string")]
    pub size: u64,
    pub reason: Reason,
    pub pattern: String,
    #[serde(skip)]
    pub modified: Option<SystemTime>,
    #[serde(skip)]
    pub revision: u64,
}

/// Replacing a file can preserve both its size and last write time.
/// Include the identity and the status-change time when available.
pub(super) fn revision(stamp: FileStamp) -> u64 {
    let mut hash = DefaultHasher::new();
    stamp.hash(&mut hash);
    hash.finish()
}

pub(super) fn file_revision(path: &Path, metadata: &Metadata) -> Result<u64> {
    Ok(revision(FileStamp::at(path, metadata).in_file(path)?))
}

#[derive(Debug, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct ReleaseScan {
    pub included: Vec<ReleaseEntry>,
    pub excluded: Vec<ReleaseEntry>,
    #[serde(serialize_with = "as_text")]
    #[ts(type = "string")]
    pub included_size: u64,
    #[serde(serialize_with = "as_text")]
    #[ts(type = "string")]
    pub excluded_size: u64,
    pub excluded_file_count: usize,
    pub incomplete_counts: bool,
    pub version: String,
}

pub(super) fn link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

// A directory or any of its parents can be replaced after it was queued.
// The caller resolves the project root once, so an intentional root alias is fine.
pub(super) fn check_folder(root: &Path, folder: &Path) -> Result<()> {
    let relative =
        folder.strip_prefix(root).map_err(|_| AppError::invalid("Expected a folder inside the release project"))?;
    let verify = |part: &Path| -> Result<()> {
        let meta = part.symlink_metadata().in_file(part)?;
        if link(&meta) || !meta.is_dir() {
            return Err(AppError::conflict("A project folder changed during the release")
                .with_details(part.display().to_string()));
        }
        Ok(())
    };
    verify(root)?;
    let mut part = root.to_owned();
    for name in relative {
        part.push(name);
        verify(&part)?;
    }
    Ok(())
}

struct Child {
    name: String,
    metadata: Metadata,
}

fn children(path: &Path, check: &impl Fn() -> Result<()>) -> Result<Vec<Child>> {
    let mut result = Vec::new();
    for item in fs::read_dir(path).in_file(path)? {
        check()?;
        let item = item.in_file(path)?;
        let name = item.file_name().into_string().map_err(|_| {
            AppError::invalid("A file name cannot be represented in a ZIP")
                .with_details(item.path().display().to_string())
        })?;
        let metadata = item.metadata().in_file(item.path())?;
        result.push(Child { name, metadata });
    }
    Ok(result)
}

// Hidden or excluded folders can contain locked backups. They should not block a release.
fn counts(root: &Path, path: &Path, check: &impl Fn() -> Result<()>, incomplete: &mut bool) -> Result<(usize, u64)> {
    let mut folders = vec![path.to_owned()];
    let mut count = 0;
    let mut size = 0;
    while let Some(dir) = folders.pop() {
        check()?;
        if check_folder(root, &dir).is_err() {
            *incomplete = true;
            continue;
        }
        let Ok(content) = fs::read_dir(&dir) else {
            *incomplete = true;
            continue;
        };
        for item in content {
            check()?;
            let Ok((item, meta)) = item.and_then(|item| Ok((item.path(), item.metadata()?))) else {
                *incomplete = true;
                continue;
            };
            if link(&meta) {
                continue;
            }
            if meta.is_dir() {
                folders.push(item);
            } else if meta.is_file() {
                count += 1;
                size += meta.len();
            }
        }
    }
    Ok((count, size))
}

fn folder_reason(
    root: &Path,
    path: &Path,
    name: &str,
    siblings: &HashSet<String>,
    check: &impl Fn() -> Result<()>,
) -> Result<Reason> {
    if name.starts_with('.') {
        return Ok(Reason::HiddenData);
    }
    if rules::unpacked(to_lower_invariant(name), siblings) {
        return Ok(Reason::UnpackedFolder);
    }
    check_folder(root, path)?;
    for item in fs::read_dir(path).in_file(path)? {
        check()?;
        let item = item.in_file(path)?;
        if rules::manifest(&item.file_name().to_string_lossy()) && item.file_type().in_file(path)?.is_file() {
            return Ok(Reason::UnpackedFolder);
        }
    }
    Ok(Reason::None)
}

fn apply_rules(
    builtin: Result<Reason>,
    patterns: &[Pattern],
    relative: &str,
    directory: bool,
) -> Result<(Reason, String)> {
    match builtin {
        Ok(Reason::None) => Ok(rules::user(patterns, relative, directory)),
        Ok(reason) => Ok((reason, String::new())),
        // A manifest lookup can fail in a locked folder. Only an explicit exclusion
        // lets us skip it. The best-effort count below reports unreadable contents.
        Err(error) if directory && error.code == ErrorCode::Io => match rules::user(patterns, relative, true) {
            matched @ (Reason::UserPattern, _) => Ok(matched),
            _ => Err(error),
        },
        Err(error) => Err(error),
    }
}

/// Use the project's own Windows-portable name checks on the archive. On Unix a literal backslash
/// is a file name character, but Windows extractors would treat it as another path component.
pub(super) fn portable(path: &str) -> Result<()> {
    if VfsPath::new(path)?.relative() != path {
        return Err(AppError::invalid("Unsafe or ambiguous archive path").with_details(path));
    }
    Ok(())
}

pub(super) fn scan(root: &Path, lines: &[String], check: impl Fn() -> Result<()>) -> Result<ReleaseScan> {
    let root = root.canonicalize().in_file(root)?;
    let patterns = Pattern::compile(lines);
    let mut result = ReleaseScan::default();
    let mut folders = vec![String::new()];
    let mut included = HashSet::new();
    while let Some(folder) = folders.pop() {
        check()?;
        let path = if folder.is_empty() { root.clone() } else { root.join(&folder) };
        check_folder(&root, &path)?;
        let content = children(&path, &check)?;
        let siblings: HashSet<_> = content
            .iter()
            .filter(|c| c.metadata.is_file() && !link(&c.metadata))
            .map(|c| to_lower_invariant(&c.name))
            .collect();
        for Child { name, metadata } in content {
            check()?;
            let relative = if folder.is_empty() { name.clone() } else { format!("{folder}/{name}") };
            let location = root.join(&relative);
            let directory = metadata.is_dir();
            let builtin = if link(&metadata) || (!metadata.is_file() && !directory) {
                Ok(Reason::Link)
            } else if directory {
                folder_reason(&root, &location, &name, &siblings, &check)
            } else {
                Ok(rules::file(&to_lower_invariant(&name), folder.is_empty(), &siblings))
            };
            let (reason, pattern) = apply_rules(builtin, &patterns, &relative, directory)?;
            if reason == Reason::None {
                portable(&relative)?;
                if directory {
                    folders.push(relative);
                    continue;
                }
                if !included.insert(to_lower_invariant(&relative)) {
                    return Err(
                        AppError::conflict("Two release files have the same name on Windows").with_details(relative)
                    );
                }
            }
            let (file_count, size) = if reason == Reason::Link {
                (1, 0)
            } else if directory {
                counts(&root, &location, &check, &mut result.incomplete_counts)?
            } else {
                (1, metadata.len())
            };
            let row = ReleaseEntry {
                relative_path: if directory { format!("{relative}/") } else { relative },
                file_count,
                size,
                reason,
                pattern,
                modified: metadata.modified().ok(),
                revision: if reason == Reason::None { file_revision(&location, &metadata)? } else { 0 },
            };
            if reason == Reason::None {
                result.included_size += size;
                result.included.push(row);
            } else {
                result.excluded_size += size;
                result.excluded_file_count += file_count;
                result.excluded.push(row);
            }
        }
    }
    for name in &included {
        for (slash, _) in name.match_indices('/') {
            if included.contains(&name[..slash]) {
                return Err(AppError::conflict("A release file is also a directory on Windows").with_details(name));
            }
        }
    }
    for rows in [&mut result.included, &mut result.excluded] {
        rows.sort_by_cached_key(|entry| entry.relative_path.to_uppercase());
    }
    // Only the build inputs matter. Saving Release.json, a new backup, or a ZIP in the project
    // should never invalidate a preview. Never accept a list of disk paths from the webview.
    let mut version = DefaultHasher::new();
    root.hash(&mut version);
    lines.hash(&mut version);
    for file in &result.included {
        (&file.relative_path, file.size, file.modified, file.revision).hash(&mut version);
    }
    result.version = format!("{:016x}", version.finish());
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_folder_requires_a_matching_exclusion() {
        let patterns = Pattern::compile(&["private/".into()]);
        let denied = || Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied).into());
        let matched = apply_rules(denied(), &patterns, "nested/private", true).unwrap();
        assert_eq!(matched, (Reason::UserPattern, "private/".into()));
        assert_eq!(apply_rules(denied(), &patterns, "public", true).unwrap_err().code, ErrorCode::Io);
        let children = Pattern::compile(&["private/*".into()]);
        assert_eq!(apply_rules(denied(), &children, "private", true).unwrap_err().code, ErrorCode::Io);
    }

    #[test]
    fn a_matching_folder_exclusion_preserves_cancellation_and_builtin_reasons() {
        let patterns = Pattern::compile(&["private/".into()]);
        let check = |reason| apply_rules(reason, &patterns, "private", true);
        assert_eq!(check(Err(AppError::cancelled())).unwrap_err().code, ErrorCode::Cancelled);
        assert_eq!(check(Ok(Reason::UnpackedFolder)).unwrap(), (Reason::UnpackedFolder, String::new()));
    }

    #[cfg(unix)]
    #[test]
    fn a_queued_directory_cannot_follow_a_redirected_parent_even_for_counts() -> Result<()> {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("release-queued-{}", std::process::id()));
        fs::create_dir(&root)?;
        let queued = root.join("parent/child");
        fs::create_dir_all(&queued)?;
        fs::write(queued.join("mod"), b"data")?;
        check_folder(&root, &queued)?;
        let moved = root.join("moved");
        fs::rename(root.join("parent"), &moved)?;
        symlink(&moved, root.join("parent"))?;
        assert_eq!(check_folder(&root, &queued).unwrap_err().code, ErrorCode::Conflict);
        let mut incomplete = false;
        assert_eq!(counts(&root, &queued, &|| Ok(()), &mut incomplete)?, (0, 0));
        assert!(incomplete);
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
