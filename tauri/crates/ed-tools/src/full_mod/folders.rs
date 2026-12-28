//! An input is identified by its canonical folder, relative path and contents.
//! The contents are checked while copying, with the complete inventory checked
//! again before the new folder is published.
use sb_contract::{AppError, InFile, Result, TaskContext};
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::VfsPath;
use sb_settings::FileIdentity;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub(super) const REPORT: &str = "SMITHBOX_MERGE_REPORT.txt";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Input {
    pub path: String,
    pub hash: [u8; 32],
}

pub(super) type Groups = BTreeMap<String, Group>;
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Group {
    pub relative: String,
    pub inputs: Vec<Input>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Folders {
    pub roots: Vec<String>,
    pub files: Groups,
    pub ignored: Vec<String>,
    pub scanned: usize,
}

pub(super) fn clean(path: &str) -> &str {
    path.trim().trim_matches('"')
}

pub(super) fn text(path: &Path) -> Result<&str> {
    path.to_str().ok_or_else(|| AppError::invalid(format!("Unsupported file name {}", path.display())))
}

fn ignore(key: &str) -> bool {
    key.starts_with(".smithbox/") || matches!(key, ".smithbox" | "project.json" | "regulation.bin.prev")
}

pub(super) fn stale(path: &str) -> AppError {
    AppError::conflict(format!("{path} changed after analysis. Analyse the folders again."))
}

fn hash(cx: &TaskContext, path: &Path, sink: &mut impl Write) -> Result<[u8; 32]> {
    let mut file = File::open(path).in_file(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 128 * 1024];
    loop {
        cx.check()?;
        let n = file.read(&mut buf).in_file(path)?;
        if n == 0 {
            return Ok(hasher.finalize().into());
        }
        hasher.update(&buf[..n]);
        sink.write_all(&buf[..n]).in_file(path)?;
    }
}

impl Input {
    pub fn copy(&self, cx: &TaskContext, sink: &mut impl Write) -> Result<()> {
        if hash(cx, Path::new(&self.path), sink)? != self.hash {
            return Err(stale(&self.path));
        }
        Ok(())
    }
    pub fn read(&self, cx: &TaskContext) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.copy(cx, &mut bytes)?;
        Ok(bytes)
    }
}

// Use one spelling of a folder throughout the output, including on case-sensitive volumes.
fn spelling(relative: &str, directories: &mut HashMap<String, String>) -> String {
    let mut parts = relative.split('/').peekable();
    let mut out = String::new();
    while let Some(part) = parts.next() {
        if !out.is_empty() {
            out.push('/');
        }
        out.push_str(part);
        if parts.peek().is_some() {
            out = directories.entry(to_lower_invariant(&out)).or_insert_with(|| out.clone()).clone();
        }
    }
    out
}

impl Folders {
    pub fn scan(cx: &TaskContext, sources: &[String], ignore_metadata: bool) -> Result<Self> {
        let mut result = Self { roots: Vec::new(), files: Groups::new(), ignored: Vec::new(), scanned: 0 };
        let mut roots = HashSet::new();
        for path in sources.iter().map(|p| clean(p)).filter(|p| !p.is_empty()) {
            let root = fs::canonicalize(path).in_file(path)?;
            let meta = root.metadata().in_file(path)?;
            if !meta.is_dir() {
                return Err(AppError::invalid(format!("{path} is not a folder")));
            }
            let name = text(&root)?;
            // Game paths ignore case. Source folders follow the host filesystem, including aliases.
            if roots.insert(FileIdentity::at(&root, &meta).in_file(path)?) {
                result.roots.push(name.to_owned());
            }
        }
        if result.roots.len() < 2 {
            return Err(AppError::invalid("Select at least two different mod folders"));
        }
        let mut directories = HashMap::new();
        for root in &result.roots {
            let mut seen = HashSet::new();
            let mut queue = vec![(PathBuf::from(root), String::new())];
            while let Some((dir, prefix)) = queue.pop() {
                cx.check()?;
                let mut entries =
                    fs::read_dir(&dir).in_file(&dir)?.collect::<std::io::Result<Vec<_>>>().in_file(&dir)?;
                entries.sort_by_key(|e| e.file_name());
                for entry in entries {
                    let path = entry.path();
                    let name = entry.file_name();
                    let name = text(Path::new(&name))?;
                    let relative = format!("{prefix}{name}");
                    let kind = entry.file_type().in_file(&path)?;
                    if name.contains('\\') || name == "." || name == ".." {
                        return Err(AppError::invalid(format!("Invalid file path {relative}")));
                    }
                    let key = to_lower_invariant(&relative);
                    if kind.is_dir() {
                        queue.push((path, format!("{relative}/")));
                        continue;
                    }
                    result.scanned += 1;
                    if ignore_metadata && ignore(&key) {
                        result.ignored.push(relative);
                        continue;
                    }
                    if !kind.is_file() {
                        return Err(AppError::invalid(format!(
                            "Cannot merge a symbolic link or special file: {relative}"
                        )));
                    }
                    VfsPath::new(&relative)?;
                    if !seen.insert(key.clone()) {
                        return Err(AppError::conflict(format!("More than one spelling of {relative} in {root}")));
                    }
                    let input = Input { path: text(&path)?.to_owned(), hash: hash(cx, &path, &mut std::io::sink())? };
                    let group = result.files.entry(key).or_insert_with(|| Group {
                        relative: spelling(&relative, &mut directories),
                        inputs: Vec::new(),
                    });
                    group.inputs.push(input);
                }
            }
        }
        if let Some(key) = directories.keys().find(|d| result.files.contains_key(*d)) {
            return Err(AppError::conflict(format!("{key} is both a file and a folder")));
        }
        Ok(result)
    }
}
