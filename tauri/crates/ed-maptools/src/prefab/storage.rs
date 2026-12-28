//! Keep nested libraries distinct. The selected file is identified by path and
//! content, so a replacement outside the editor cannot be imported or removed silently.
use super::{codec::Prefab, *};
use sb_contract::{InFile, TaskContext};
use sb_project::vfs::{ProjectFiles, VfsPath};
use sha2::{Digest, Sha256};
use std::{path::Path, sync::Arc};

const ROOT: &str = ".smithbox/MSB/Prefabs";

#[derive(Clone, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub(super) enum Source {
    Library { file: String },
    External { path: String },
}

#[derive(Serialize, Deserialize, TS)]
pub(super) struct Snapshot {
    pub source: Source,
    pub digest: [u8; 32],
}

#[derive(Serialize, TS)]
pub(super) struct Item {
    stamp: Snapshot,
    name: String,
    tags: Vec<String>,
    game: ProjectType,
}

#[derive(Serialize, TS)]
pub(super) struct Library {
    items: Vec<Item>,
    errors: Vec<String>,
    directory: String,
}

#[derive(Serialize, TS)]
pub(super) struct Preview {
    item: Item,
    objects: Vec<(String, String)>,
}

fn stored(file: &str) -> Result<VfsPath> {
    let relative = VfsPath::new(file)?;
    if relative.relative() != file || !relative.key().ends_with(".json") || relative.file_name().len() <= 5 {
        return Err(AppError::invalid("Expected a relative prefab JSON path"));
    }
    VfsPath::new(ROOT)?.join(file)
}

pub(super) fn destination(name: &str) -> Result<VfsPath> {
    if name.trim() != name || name.is_empty() || name.contains(['/', '\\']) || name.ends_with('.') {
        return Err(AppError::invalid("Enter a prefab file name without a folder or trailing dot"));
    }
    stored(&format!("{name}.json"))
}

pub(super) fn files(p: &Project) -> Result<ProjectFiles> {
    Ok(p.parts.get::<ProjectModel>()?.files.clone())
}

impl Source {
    fn read(&self, files: &ProjectFiles) -> Result<Arc<[u8]>> {
        match self {
            Self::Library { file } => {
                let path = stored(file)?;
                files.check_unlinked(&path)?;
                files.project().read(&path)
            }
            Self::External { path } => {
                let path = Path::new(path);
                if !path.is_absolute()
                    || !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))
                    || !path.is_file()
                {
                    return Err(AppError::invalid("Select a prefab JSON file"));
                }
                Ok(std::fs::read(path).in_file(path)?.into())
            }
        }
    }

    fn parse(self, files: &ProjectFiles) -> Result<(Snapshot, Prefab)> {
        let bytes = self.read(files)?;
        let prefab = Prefab::read(&bytes)?;
        let stamp = Snapshot { source: self, digest: <[u8; 32]>::from(Sha256::digest(&bytes)) };
        Ok((stamp, prefab))
    }
}
impl Snapshot {
    pub fn verify(&self, files: &ProjectFiles) -> Result<Arc<[u8]>> {
        let bytes = self.source.read(files)?;
        if self.digest != <[u8; 32]>::from(Sha256::digest(&bytes)) {
            return Err(stale());
        }
        Ok(bytes)
    }
}

fn item(stamp: Snapshot, prefab: Prefab) -> Item {
    Item { stamp, name: prefab.prefab_name, tags: prefab.tag_list.unwrap_or_default(), game: prefab.game }
}

pub(super) fn list(cx: TaskContext, (): ()) -> Result<Library> {
    let files = cx.read(files)?;
    let directory = files.root().join(ROOT).to_string_lossy().into_owned();
    let root = VfsPath::new(ROOT)?;
    let mut result = Library { items: Vec::new(), errors: Vec::new(), directory };
    let mut folders = vec![(root, String::new())];
    while let Some((folder, prefix)) = folders.pop() {
        if let Err(error) = files.check_unlinked(&folder) {
            result.errors.push(error.to_string());
            continue;
        }
        for child in files.project().list(&folder)? {
            cx.check()?;
            let file = format!("{prefix}{}", child.name);
            if child.is_folder {
                folders.push((folder.join(&child.name)?, format!("{file}/")));
            } else if file.to_ascii_lowercase().ends_with(".json") {
                match (Source::Library { file: file.clone() }).parse(&files) {
                    Ok((stamp, prefab)) => result.items.push(item(stamp, prefab)),
                    Err(error) => result.errors.push(format!("{file}: {error}")),
                }
            }
        }
    }
    result.items.sort_by_cached_key(|v| v.name.to_lowercase());
    Ok(result)
}

pub(super) fn inspect(cx: TaskContext, source: Source) -> Result<Preview> {
    let (files, game) = cx.read(|p| Ok((files(p)?, game(p)?)))?;
    let (stamp, prefab) = source.parse(&files)?;
    let objects = prefab
        .entries(game)?
        .iter()
        .map(|e| {
            let name = e.object_type().name.rsplit('+').next().unwrap_or_default().to_owned();
            (name, e.name().to_owned())
        })
        .collect();
    Ok(Preview { item: item(stamp, prefab), objects })
}

pub(super) fn remove(cx: TaskContext, stamp: Snapshot) -> Result<String> {
    let Source::Library { file } = &stamp.source else {
        return Err(AppError::invalid("Only project prefabs can be removed"));
    };
    let files = cx.read(files)?;
    let path = stored(file)?;
    let guard = files.reserve(std::slice::from_ref(&path));
    cx.check()?;
    guard.run(|| {
        stamp.verify(&files)?;
        files.check_unlinked(&VfsPath::new(".backup")?)?;
        files.remove(&path)?.map(|m| m.to_string_lossy().into_owned()).ok_or_else(stale)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn project_library_cannot_be_escaped() {
        for bad in ["", ".", "a/b", "../outside", "a\\b", "con", "a:b", "x "] {
            assert!(destination(bad).is_err(), "{bad}");
        }
        assert!(stored("../other.json").is_err());
        assert!(stored("other/name.txt").is_err());
        assert!(stored("/some/file.json").is_err());
        assert_eq!(stored("castle/gate.json").unwrap().relative(), ".smithbox/MSB/Prefabs/castle/gate.json");
    }
}
