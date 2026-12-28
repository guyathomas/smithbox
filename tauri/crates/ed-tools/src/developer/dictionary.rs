//! The developer dictionary retains the original path, archive and validation
//! flag, including missing game files omitted by the regular project locator.
use sb_contract::{AppError, InFile, ProjectType, Result};
use sb_io::encoding::to_lower_invariant;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fs, path::Path};

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Dictionary {
    pub entries: Vec<Entry>,
}

/// A game dictionary can contain several hundred thousand names. The
/// validation pass keeps its flags separately and serializes entries one at
/// a time, leaving the shared dictionary available to other tasks.
#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Validated<'a> {
    entries: VerifiedEntries<'a>,
}

struct VerifiedEntries<'a>(&'a [Entry], &'a [bool]);

impl Dictionary {
    pub fn validated<'a>(&'a self, flags: &'a [bool]) -> Validated<'a> {
        debug_assert_eq!(self.entries.len(), flags.len());
        Validated { entries: VerifiedEntries(&self.entries, flags) }
    }
}

impl Serialize for VerifiedEntries<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer
            .collect_seq(self.0.iter().zip(self.1).map(|(entry, &validated)| Entry { validated, ..entry.clone() }))
    }
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(rename_all = "PascalCase", default)]
pub(super) struct Entry {
    pub archive: String,
    pub path: String,
    pub folder: String,
    pub filename: String,
    pub extension: String,
    pub validated: bool,
}

fn split(s: &str) -> (&str, &str) {
    s.rsplit_once('.').unwrap_or((s, ""))
}

impl Entry {
    fn from(archive: &str, path: String, unpacked: bool) -> Self {
        let (folder, file) =
            path.rsplit_once('/').map_or(("", path.as_str()), |(d, s)| (if d.is_empty() { "/" } else { d }, s));
        let (name, ext) = split(file);
        // Unlike the archive importer, the directory scan keeps "dcx" as
        // the extension of a file like x.dcx without an inner extension.
        let (name, ext) = if unpacked {
            if ext.eq_ignore_ascii_case("dcx") && !split(name).1.is_empty() {
                split(name)
            } else {
                (name, ext)
            }
        } else if path.contains(".dcx") {
            split(name)
        } else {
            (name, ext)
        };
        Self {
            archive: archive.to_owned(),
            folder: folder.to_owned(),
            filename: name.to_owned(),
            extension: if unpacked { to_lower_invariant(ext) } else { ext.to_owned() },
            path,
            validated: false,
        }
    }
    fn map(&self) -> bool {
        self.folder.starts_with("/map")
    }
    fn sd(&self) -> bool {
        self.archive.contains("sd")
    }
    pub fn msb(&self) -> bool {
        self.map() && self.extension == "msb" && !self.folder.contains("autoroute") && !self.sd()
    }
    pub fn asset(&self, game: ProjectType) -> bool {
        use ProjectType::*;
        match game {
            DS1 | DS3 | BB | SDT => self.extension == "objbnd" && self.folder.starts_with("/obj"),
            DS2S | DS2 => self.extension == "bnd" && self.folder.starts_with("/model/obj"),
            ER | AC6 | NR | DB | DB_NT => {
                self.extension == "geombnd" && self.folder.starts_with("/asset") && !self.sd()
            }
            _ => false,
        }
    }
    pub fn piece(&self, game: ProjectType) -> bool {
        use ProjectType::*;
        match game {
            DS2S | DS2 => self.extension == "mapbhd" && self.folder.starts_with("/model/map"),
            DS1 | DS1R | BB | DES => self.map() && self.extension == "flver",
            ER | AC6 | NR | DB | DB_NT => self.map() && self.extension == "mapbnd" && !self.sd(),
            _ => self.map() && self.extension == "mapbnd",
        }
    }
    pub fn collision(&self, game: ProjectType) -> bool {
        use ProjectType::*;
        self.map()
            && self.extension == "hkxbhd"
            && match game {
                ER | AC6 | NR | DB | DB_NT => !self.sd(),
                DS1R | DS3 | BB | SDT => true,
                _ => false,
            }
    }
}

/// All five fields compared by FileDictionaryEntry.Equals are determined
/// by the source archive and full path. Preserve first spelling and order.
fn add(entries: &mut Vec<Entry>, seen: &mut HashSet<(String, String)>, archive: &str, path: String, unpacked: bool) {
    if seen.insert((to_lower_invariant(archive), to_lower_invariant(&path))) {
        entries.push(Entry::from(archive, path, unpacked));
    }
}

pub(super) fn uxm(text: &str, check: &impl Fn() -> Result<()>) -> Result<Dictionary> {
    let mut archive = String::new();
    let mut seen = HashSet::new();
    let mut entries = Vec::new();
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        if i % 2048 == 0 {
            check()?;
        }
        let line = line.trim_end_matches('\r');
        if line.starts_with('#') {
            archive = line.replace('#', "");
        } else if !line.is_empty() && line != " " {
            add(&mut entries, &mut seen, &archive, line.replace('\\', "/"), false);
        }
    }
    Ok(Dictionary { entries })
}

pub(super) fn unpacked(root: &Path, check: &impl Fn() -> Result<()>) -> Result<Dictionary> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        check()?;
        let mut children = fs::read_dir(&dir).in_file(&dir)?.collect::<std::io::Result<Vec<_>>>().in_file(&dir)?;
        children.sort_by_cached_key(|entry| entry.file_name());
        for (i, child) in children.into_iter().rev().enumerate() {
            if i % 1024 == 0 {
                check()?;
            }
            let path = child.path();
            let kind = child.file_type().in_file(&path)?;
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() {
                let name = path
                    .strip_prefix(root)
                    .ok()
                    .and_then(|s| s.to_str())
                    .ok_or_else(|| AppError::invalid(format!("Invalid path {}", path.display())))?;
                add(&mut entries, &mut seen, "", format!("/{}", name.replace('\\', "/")), true);
            }
        }
    }
    entries.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    Ok(Dictionary { entries })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use sha2::{Digest, Sha256};

    #[test]
    fn uxm_and_both_layouts_match_the_developer_panel() {
        let oracle: Value = serde_json::from_str(include_str!("../../tests/fixtures/developer/exports.json")).unwrap();
        let listed = uxm(oracle["Source"].as_str().unwrap(), &|| Ok(())).unwrap();
        assert_eq!(serde_json::to_value(&listed).unwrap(), oracle["Dictionary"]);
        for expected in oracle["Layouts"].as_array().unwrap() {
            let layout = super::super::layout::layout(expected["Dlc"].as_bool().unwrap());
            assert_eq!(layout.lines().count(), expected["Count"].as_u64().unwrap() as usize);
            assert_eq!(layout.lines().next().unwrap(), expected["First"]);
            assert_eq!(layout.lines().next_back().unwrap(), expected["Last"]);
            let hash = Sha256::digest(layout.as_bytes()).iter().map(|byte| format!("{byte:02X}")).collect::<String>();
            assert_eq!(hash, expected["Hash"]);
        }
    }

    #[test]
    fn directory_scan_extracts_the_inner_extension_only_when_present() {
        let entry = Entry::from("", "/map/m10/Foo.FlvEr.DCX".into(), true);
        assert_eq!(entry.folder, "/map/m10");
        assert_eq!(entry.filename, "Foo");
        assert_eq!(entry.extension, "flver");
        assert_eq!(Entry::from("", "/a.DCX".into(), true).extension, "dcx");
    }
}
