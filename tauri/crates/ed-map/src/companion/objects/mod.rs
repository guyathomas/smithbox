//! Companion files that put objects under an MSB's map offset. Each tree is saved from the
//! children of its own file, preserving opaque metadata and the other entries in a shared binder.
mod archive;
mod entries;

use super::{Fingerprint, SavedBytes, Writing};
use crate::session::{
    EntityData, EntityKind, FileKind, MapBank, MapSession, MapSource, NewFile, NewNode, OpenFile, OpenMap, Publish,
};
use entries::{Document, Items};
use sb_contract::{AppError, DocId, Part, Project, ProjectType, Registry, Result, TaskContext};
use sb_edit::PendingFile;
use sb_mapfiles::fvb::Volume;
use sb_maps::read::read_options;
use sb_project::project_model::{FileEntry, FileKind as SourceKind};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

pub(super) fn register(r: &mut Registry) {
    use FileKind::*;
    for kind in [AIP, MPW, MSLD, BTAB, BTPB, FVB, ACB] {
        r.service::<dyn MapBank>(Arc::new(Objects(kind)));
    }
}

struct Objects(FileKind);

#[derive(Default)]
struct Opened(HashMap<DocId, SavedBytes>);
impl Part for Opened {}

impl Objects {
    fn sources<'a>(&self, source: &'a MapSource) -> Vec<&'a FileEntry> {
        use FileKind::*;
        use ProjectType::*;
        let game = source.model.descriptor.project_type;
        let id = source.map.name.as_str();
        let kind = match (self.0, game) {
            (AIP, ER) => SourceKind::AutoInvadePoints,
            (MPW, ER) => SourceKind::MultiplayerWalls,
            (MSLD, AC6) => SourceKind::MapLimits,
            (BTAB, BB | DS3 | DS2 | DS2S) => SourceKind::LightAtlases,
            (BTPB, BB | DS3 | DS2 | DS2S) => SourceKind::LightProbes,
            (ACB, DS2 | DS2S) => SourceKind::MapPieces,
            (FVB, AC6 | ER | NR) => SourceKind::FogVolumes,
            _ => return Vec::new(),
        };
        let block = if matches!(game, DS2 | DS2S) { id.strip_prefix('m').unwrap_or(id) } else { id };
        let mut seen = HashSet::new();
        let mut result: Vec<_> = source
            .model
            .locator
            .list(kind)
            .iter()
            .filter(|entry| {
                let name = entry.name.as_str();
                let wanted = match self.0 {
                    AIP => true,
                    MPW | MSLD => name.eq_ignore_ascii_case(id),
                    FVB => {
                        name.get(..id.len()).is_some_and(|s| s.eq_ignore_ascii_case(id))
                            && name.as_bytes().get(id.len()) == Some(&b'_')
                    }
                    _ => !block.is_empty() && name.contains(block),
                };
                wanted && seen.insert(&entry.path)
            })
            .collect();
        if self.0 == FVB {
            result.sort_by_cached_key(|e| e.name.to_ascii_lowercase());
        }
        result
    }
}

/// A background preview uses the base bake of each file, with the first
/// variant by name as fallback. Read DS2's split GI archives exactly as the
/// map session does, without adding anything to its save set.
pub(crate) fn preview_lighting(source: &MapSource) -> (Vec<sb_assets::BtabEntry>, Vec<sb_mapfiles::btpb::Group>) {
    let options = read_options(source.model.descriptor.project_type, &source.settings);
    let selected = |kind| -> Result<Option<Document>> {
        let mut files = Objects(kind).sources(source);
        files.sort_by_cached_key(|entry| (!entry.name.ends_with("_0000"), entry.name.to_ascii_lowercase()));
        let Some(entry) = files.first() else { return Ok(None) };
        let storage = archive::Storage::new(kind, &entry.path, &source.map.name)?;
        storage
            .read(source.model.files.fs(), &options)?
            .map(|bytes| Document::read(kind, &bytes, &options).map(|(d, _)| d))
            .transpose()
    };
    let read = |kind| {
        selected(kind).unwrap_or_else(|e| {
            tracing::warn!(map = %source.map.name, "Skipping {kind:?} in map preview: {e}");
            None
        })
    };
    let atlas = match read(FileKind::BTAB) {
        Some(Document::Atlas(file)) => file.entries,
        _ => vec![],
    };
    let probes = match read(FileKind::BTPB) {
        Some(Document::Probes(file)) => file.groups,
        _ => vec![],
    };
    (atlas, probes)
}

impl MapBank for Objects {
    fn kind(&self) -> FileKind {
        self.0
    }

    fn read(&self, cx: &TaskContext, source: &MapSource) -> Result<Option<Publish>> {
        let options = read_options(source.model.descriptor.project_type, &source.settings);
        let mut files = Vec::new();
        for entry in self.sources(source) {
            cx.check()?;
            let storage = archive::Storage::new(self.0, &entry.path, &source.map.name)?;
            let loaded = storage.read(source.model.files.fs(), &options).and_then(|raw| {
                raw.map(|bytes| Document::read(self.0, &bytes, &options).map(|(d, _)| (d, Fingerprint::of(&bytes))))
                    .transpose()
            });
            let (doc, fingerprint) = match loaded {
                Ok(Some(doc)) => doc,
                Ok(None) => continue,
                Err(error) => {
                    tracing::error!("Reading {:?} from {} failed: {error}", self.0, entry.path);
                    continue;
                }
            };
            let name = match self.0 {
                FileKind::AIP => source.map.name.clone(),
                FileKind::MPW | FileKind::MSLD => format!("{} ({:?})", source.map.name, self.0),
                _ => entry.name.clone(),
            };
            let node = NewNode {
                at_root: false,
                kind: EntityKind::Editor,
                data: EntityData::File(name),
                children: doc.objects(),
            };
            files.push((NewFile { kind: self.0, path: entry.path.clone(), node: Some(node) }, fingerprint));
        }
        if files.is_empty() {
            return Ok(None);
        }
        Ok(Some(Box::new(move |project, map| {
            for (f, fingerprint) in files {
                let doc = MapSession::open_file(project, map, f)?;
                project.parts.get_or_default::<Opened>().0.insert(doc, Arc::new(parking_lot::Mutex::new(fingerprint)));
            }
            Ok(())
        })))
    }

    fn save(&self, project: &Project, map: &OpenMap, due: &[DocId]) -> Result<Vec<PendingFile>> {
        let Ok(opened) = project.parts.get::<Opened>() else { return Ok(Vec::new()) };
        let writing = Writing::new(project)?;
        map.files()
            .iter()
            .filter(|f| due.contains(&f.doc))
            .filter_map(|f| Some(pending(map, f, writing.clone(), opened.0.get(&f.doc)?.clone())))
            .collect()
    }

    fn unload(&self, project: &mut Project, map: DocId) {
        let docs = project
            .parts
            .get::<MapSession>()
            .and_then(|s| s.map(map))
            .map(|m| m.files().iter().filter(|f| f.kind == self.0).map(|f| f.doc).collect::<Vec<_>>());
        if let (Ok(docs), Ok(opened)) = (docs, project.parts.get_mut::<Opened>()) {
            for doc in docs {
                opened.0.remove(&doc);
            }
        }
    }
}

fn pending(map: &OpenMap, file: &OpenFile, writing: Writing, saved: SavedBytes) -> Result<PendingFile> {
    let storage = archive::Storage::new(file.kind, &file.path, map.name())?;
    let node = file.node.ok_or_else(|| AppError::internal("Missing companion file node"))?;
    let items = Items::of(map, node)?;
    let kind = file.kind;
    Ok(PendingFile::new(format!("{} ({kind:?})", file.path), vec![file.doc], storage.paths(), move |files| {
        storage.write(files, &writing, &saved, |data| {
            let (mut doc, compression) = Document::read(kind, data, &writing.options)?;
            let before = doc.bytes()?;
            doc.replace(items)?;
            let after = doc.bytes()?;
            if after == before {
                return Ok(None);
            }
            writing.pack(after, compression).map(Some)
        })
    }))
}

/// The names used by the loaded fog volumes. Reads the current edited objects.
pub fn fog_textures(map: &OpenMap) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut names = Vec::new();
    for (_, entity) in map.of_kind(EntityKind::FogVolume) {
        let Some(v) = entity.data().downcast_ref::<Volume>() else { continue };
        for name in [&v.height_map_name, &v.color_map_name, &v.texture_name3].into_iter().flatten() {
            if !name.is_empty() && seen.insert(name.to_ascii_lowercase()) {
                names.push(name.clone())
            }
        }
    }
    names
}
