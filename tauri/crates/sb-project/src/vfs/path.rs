use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::str::FromStr;

use sb_contract::{AppError, Result};
use sb_io::encoding::to_lower_invariant;
use serde::{Deserialize, Serialize};

/// A file or folder in the project and the game: `/map/mapstudio/m10_00_00_00.msb.dcx`. It can't name anything outside
/// of them. Paths that differ only in case are equal, because the games and Windows don't tell them apart.
#[derive(Clone, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct VfsPath {
    text: String,
    /// In lower case.
    key: String,
}

impl VfsPath {
    /// Takes both kinds of slashes, with or without one at the start. Refuses what would leave the root, and names that
    /// mean something else to Windows, on every system: a project may be moved to another.
    pub fn new(path: &str) -> Result<Self> {
        let mut text = String::with_capacity(path.len() + 1);
        for part in path.trim().split(['/', '\\']).filter(|part| !part.is_empty() && *part != ".") {
            check(part)
                .map_err(|reason| AppError::invalid(format!("\"{path}\" isn't a path in a project: {reason}")))?;
            text.push('/');
            text.push_str(part);
        }
        Ok(Self::from_checked(if text.is_empty() { "/".to_owned() } else { text }))
    }

    fn from_checked(text: String) -> Self {
        Self { key: to_lower_invariant(&text), text }
    }

    /// The folder that has everything else.
    pub fn root() -> Self {
        Self::from_checked("/".to_owned())
    }

    /// With forward slashes, starting with one.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Without the slash at the start.
    pub fn relative(&self) -> &str {
        &self.text[1..]
    }

    /// In lower case: the same for all spellings of a path.
    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn parts(&self) -> impl DoubleEndedIterator<Item = &str> {
        self.text.split('/').filter(|part| !part.is_empty())
    }

    /// Empty for the root.
    pub fn file_name(&self) -> &str {
        self.text.rsplit('/').next().unwrap_or_default()
    }

    /// The folder it is in; the root's is the root.
    pub fn parent(&self) -> Self {
        match self.text.rfind('/') {
            Some(end) if end > 0 => Self::from_checked(self.text[..end].to_owned()),
            _ => Self::root(),
        }
    }

    pub fn join(&self, path: &str) -> Result<Self> {
        Self::new(&format!("{}/{path}", self.text))
    }

    /// `/a.bin` with `.prev` is `/a.bin.prev`.
    pub fn with_suffix(&self, suffix: &str) -> Result<Self> {
        Self::new(&format!("{}{suffix}", self.text))
    }

    /// Whether it ends with this, in any case. `extension` is given in lower case.
    pub fn has_extension(&self, extension: &str) -> bool {
        self.key.ends_with(extension)
    }
}

fn check(part: &str) -> Result<(), &'static str> {
    if part == ".." {
        return Err("it leaves the folder");
    }
    // A colon makes a drive or a stream inside a file
    if part.contains(|c: char| c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|')) {
        return Err("it has characters that aren't allowed in file names");
    }
    // Windows drops these, so "a.bin." would be another name for "a.bin"
    if part.ends_with(['.', ' ']) {
        return Err("a name ends with a dot or a space");
    }
    let stem = part.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let numbered = |name| {
        stem.strip_prefix(name)
            .is_some_and(|n: &str| matches!(n, "¹" | "²" | "³") || n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
    };
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || numbered("COM")
        || numbered("LPT")
    {
        return Err("Windows keeps that name for a device");
    }
    Ok(())
}

impl PartialEq for VfsPath {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for VfsPath {}

impl Hash for VfsPath {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}

impl PartialOrd for VfsPath {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for VfsPath {
    fn cmp(&self, other: &Self) -> Ordering {
        self.key.cmp(&other.key)
    }
}

impl fmt::Display for VfsPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.text)
    }
}

impl fmt::Debug for VfsPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.text, f)
    }
}

impl FromStr for VfsPath {
    type Err = AppError;

    fn from_str(path: &str) -> Result<Self> {
        Self::new(path)
    }
}

impl TryFrom<&str> for VfsPath {
    type Error = AppError;

    fn try_from(path: &str) -> Result<Self> {
        Self::new(path)
    }
}

impl TryFrom<String> for VfsPath {
    type Error = AppError;

    fn try_from(path: String) -> Result<Self> {
        Self::new(&path)
    }
}

impl From<VfsPath> for String {
    fn from(path: VfsPath) -> Self {
        path.text
    }
}
