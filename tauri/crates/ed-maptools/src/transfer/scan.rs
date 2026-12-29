//! MapTextureTransferScan. Build an index from headers alone. Scan each model once and
//! prefer a source whose map or area agrees with the path in the FLVER.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use sb_assets::tpf::names::packed_files;
use sb_containers::ReadOptions;
use sb_contract::{AppError, ProjectType, Result};
use sb_project::vfs::VfsPath;
use serde::Serialize;
use ts_rs::TS;

use super::{model, profile};

pub(super) struct Model {
    pub name: String,
    pub parts: usize,
    pub path: Option<VfsPath>,
    pub inner: String,
}

#[derive(Clone, Serialize, TS, Debug)]
pub(super) struct Missing {
    pub name: String,
    pub sources: Vec<String>,
    pub texture_paths: Vec<String>,
    pub used_by: BTreeSet<String>,
}

#[derive(Clone, Serialize, TS, Debug)]
pub(super) struct NotFound {
    pub name: String,
    pub texture_path: String,
    pub used_by: BTreeSet<String>,
}

#[derive(Clone, Default, Serialize, TS, Debug)]
pub(super) struct TextureScan {
    pub id: u32,
    pub target_key: String,
    pub target_binders: Vec<String>,
    model_count: usize,
    used_count: usize,
    present_count: usize,
    own_tpf_count: usize,
    pub missing: Vec<Missing>,
    not_found: Vec<NotFound>,
    problems: Vec<String>,
}

pub(super) struct Input {
    pub game: ProjectType,
    pub target: String,
    pub paths: Vec<VfsPath>,
    pub models: Vec<Model>,
    pub options: ReadOptions,
}

impl Input {
    pub fn run(
        &self,
        read: impl Fn(&VfsPath) -> Result<Arc<[u8]>>,
        pair: impl Fn(&VfsPath, &VfsPath) -> Result<[Arc<[u8]>; 2]>,
        progress: impl Fn(usize, usize, &str) -> Result<()>,
    ) -> Result<TextureScan> {
        let total = self.paths.len() + self.models.len();
        let mut scan = TextureScan { target_key: self.target.clone(), ..Default::default() };
        let mut index = HashMap::<String, Vec<&str>>::new();
        let target = &self.target;
        for (i, path) in self.paths.iter().enumerate() {
            progress(i, total, path.as_str())?;
            if profile::binder(self.game, path.as_str()).as_ref() == Some(target) {
                scan.target_binders.push(path.as_str().to_owned())
            }
            let files = read(path).and_then(|data| {
                packed_files(&data, &self.options).ok_or_else(|| AppError::invalid("Invalid texture binder"))
            });
            match files {
                Ok(files) => {
                    for file in files {
                        if let Some(name) = file.name.filter(|name| ed_texture::bank::is_tpf_name(name)) {
                            let paths = index.entry(profile::stem(&name)).or_default();
                            if !paths.last().is_some_and(|v| v.eq_ignore_ascii_case(path.as_str())) {
                                paths.push(path.as_str());
                            }
                        }
                    }
                }
                Err(e) => scan.problems.push(format!("{path}: {e}")),
            }
        }
        let targets = scan.target_binders.iter().map(String::as_str).collect::<HashSet<_>>();
        let mut used = HashSet::new();
        let mut present = HashSet::new();
        let mut own = HashSet::new();
        let mut missing = BTreeMap::new();
        let mut absent = BTreeMap::new();
        for (i, model) in self.models.iter().enumerate() {
            progress(i + self.paths.len(), total, &model.name)?;
            let Some(path) = &model.path else {
                scan.problems.push(format!("{} has no model path", model.name));
                continue;
            };
            let references = match model::read(&read, &pair, &self.options, path, &model.inner) {
                Ok(refs) => refs,
                Err(e) => {
                    scan.problems.push(format!("{} ({path}): {e}", model.name));
                    continue;
                }
            };
            scan.model_count += 1;
            let label = if model.parts > 1 { format!("{} ({})", model.name, model.parts) } else { model.name.clone() };
            for path in references.paths.into_values() {
                let name = profile::stem(&path);
                if name.is_empty() {
                    continue;
                }
                used.insert(name.clone());
                if references.own.contains(&name) {
                    own.insert(name);
                    continue;
                }
                let Some(holders) = index.get(&name) else {
                    absent
                        .entry(name.clone())
                        .or_insert_with(|| NotFound { name, texture_path: path, used_by: BTreeSet::new() })
                        .used_by
                        .insert(label.clone());
                    continue;
                };
                if holders.iter().any(|h| targets.contains(*h)) {
                    present.insert(name);
                    continue;
                }
                let item = missing.entry(name.clone()).or_insert_with(|| {
                    let key = profile::texture_key(self.game, &path);
                    let mut sources: Vec<_> = holders.iter().map(|p| p.to_string()).collect();
                    sources.sort_by_cached_key(|p| (profile::binder(self.game, p) != key, p.to_ascii_lowercase()));
                    sources.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
                    Missing { name, sources, texture_paths: Vec::new(), used_by: BTreeSet::new() }
                });
                item.used_by.insert(label.clone());
                if !item.texture_paths.iter().any(|p| p.eq_ignore_ascii_case(&path)) {
                    item.texture_paths.push(path);
                }
            }
        }
        scan.used_count = used.len();
        scan.present_count = present.len();
        scan.own_tpf_count = own.len();
        scan.missing = missing.into_values().collect();
        scan.not_found = absent.into_values().collect();
        progress(total, total, "")?;
        Ok(scan)
    }
}

#[test]
fn texture_scan_matches_the_linked_csharp_for_all_fields() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/transfer");
    let paths = ["m10/m10_0000", "m11/m11_0000", "m12/m12_0001"]
        .iter()
        .map(|s| VfsPath::new(&format!("/map/{s}.tpfbhd")).unwrap())
        .collect();
    let models = vec![Model {
        name: "m000007".into(),
        parts: 2,
        path: Some(VfsPath::new("model.flver").unwrap()),
        inner: "m000007".into(),
    }];
    let read = |path: &VfsPath| -> Result<Arc<[u8]>> { Ok(std::fs::read(fixture.join(path.relative()))?.into()) };
    let scan = Input { game: ProjectType::DS3, target: "m10".into(), paths, models, options: ReadOptions::default() }
        .run(read, |a, b| Ok([read(a)?, read(b)?]), |_, _, _| Ok(()))
        .unwrap();
    assert!(scan.problems.is_empty(), "{:?}", scan.problems);
    let actual = serde_json::json!({
        "ModelCount":scan.model_count,"UsedCount":scan.used_count,"PresentCount":scan.present_count,
        "OwnTpfCount":scan.own_tpf_count,"TargetBinders":scan.target_binders,
        "Missing":scan.missing.iter().map(|m|serde_json::json!({"Name":m.name,"Sources":m.sources,"TexturePaths":m.texture_paths,"UsedBy":m.used_by})).collect::<Vec<_>>(),
        "NotFound":scan.not_found.iter().map(|m|serde_json::json!({"Name":m.name,"TexturePath":m.texture_path,"UsedBy":m.used_by})).collect::<Vec<_>>(),
    });
    let expected: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fixture.join("scan.json")).unwrap()).unwrap();
    assert_eq!(actual, expected);
}
