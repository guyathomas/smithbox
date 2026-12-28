//! Offscreen model and mesh thumbnails. A model request holds an isolated resource pool for exactly
//! one draw. The project retains the rendered pixels, never a live mesh or its vertex buffers.
mod draw;

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sb_assets::tpf::DxgiFormat;
use sb_contract::event::PreviewsChanged;
use sb_contract::services::thumbnails::{Picture, PictureOf, Thumbnails};
use sb_contract::{AppError, Bytes, Event, Part, Registry, Result, TaskContext};
use sb_io::Vector3;
use sb_project::locators::{asset_map_id, models, ResourceDescriptor};
use sb_project::project_model::ProjectModel;
use sb_texture::{resize, Image};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::capture::SnapshotPixels;
use crate::collision::{Color, Surface};
use crate::editor::Assets;
use crate::flver_model::ModelResource;
use crate::mesh_proxies::MeshSource;
use crate::resources::{Kind, Kinds, LoadOptions};

pub const RESOLUTION: u32 = 256;
pub const CAPACITY: usize = 1000;

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq, Deserialize, Serialize, TS)]
pub enum ModelPreviewKind {
    Character,
    Asset,
    MapPiece,
}

#[derive(Debug, Clone, Hash, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ModelPreviewEntry {
    pub id: String,
    pub kind: ModelPreviewKind,
    pub map_id: Option<String>,
}

impl ModelPreviewEntry {
    /// Accept names and virtual paths. Only identifiers are passed to the project's model locators.
    pub fn from_path(path: &str) -> Option<Self> {
        let path = path.to_ascii_lowercase();
        let mut pieces = path.trim_start_matches(['/', '\\']).split(['/', '\\']);
        let id = pieces.next_back()?.split('.').next()?.to_owned();
        let first = *id.as_bytes().first()?;
        let (kind, map_id) = if path.contains(['/', '\\']) {
            // The same base name occurs in unrelated containers, including menu textures and parts.
            match pieces.next()? {
                "chr" => (ModelPreviewKind::Character, None),
                "asset" | "obj" => (ModelPreviewKind::Asset, None),
                "map" => {
                    let folder = pieces.rfind(|part| part.starts_with('m') && part.contains('_'))?;
                    (ModelPreviewKind::MapPiece, Some(folder.to_owned()))
                }
                _ => return None,
            }
        } else {
            match first {
                b'c' => (ModelPreviewKind::Character, None),
                b'a' | b'o' => (ModelPreviewKind::Asset, None),
                _ => return None,
            }
        };
        Some(Self { id, kind, map_id })
    }

    fn descriptor(&self, project: &ProjectModel) -> Result<ResourceDescriptor> {
        let valid = |id: &str| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !valid(&self.id) {
            return Err(AppError::invalid("Invalid model identifier"));
        }
        let name = self.id.replace("aeg", "AEG");
        Ok(match self.kind {
            ModelPreviewKind::Character => models::character(project, &name),
            ModelPreviewKind::Asset => models::object(project, &name),
            ModelPreviewKind::MapPiece => {
                let map = self
                    .map_id
                    .as_deref()
                    .filter(|id| valid(id))
                    .ok_or_else(|| AppError::invalid("A map piece needs its map identifier"))?;
                let folder = asset_map_id(project, map).unwrap_or_else(|| map.to_owned());
                models::map_piece(project, &folder, &name)
            }
        })
    }
}

#[derive(Default)]
struct Cache {
    assets: Option<Arc<Assets>>,
    pixels: HashMap<ModelPreviewEntry, Option<Arc<SnapshotPixels>>>,
    order: VecDeque<ModelPreviewEntry>,
}

impl Cache {
    fn put(&mut self, entry: ModelPreviewEntry, pixels: Option<Arc<SnapshotPixels>>) {
        if self.order.len() >= CAPACITY {
            if let Some(first) = self.order.pop_front() {
                self.pixels.remove(&first);
            }
        }
        self.order.push_back(entry.clone());
        self.pixels.insert(entry, pixels);
    }
}

#[derive(Default)]
struct ProjectCache(Arc<Mutex<Cache>>);
impl Part for ProjectCache {}

/// Stop using the old cache immediately even while its final thumbnail finishes.
pub fn clear(project: &mut sb_contract::Project) -> Result<()> {
    let previous = std::mem::take(project.parts.get_or_default::<ProjectCache>());
    project.emit(Event::PreviewsChanged(PreviewsChanged { project: project.id }));
    // A resource worker may be finishing a query under a project read lock.
    std::thread::spawn(move || drop(previous));
    Ok(())
}

fn cache(cx: &TaskContext) -> Result<Arc<Mutex<Cache>>> {
    cx.edit(|project| Ok(project.parts.get_or_default::<ProjectCache>().0.clone()))
}

fn loaded(cx: &TaskContext, assets: &Arc<Assets>, entry: &ModelPreviewEntry) -> Result<Option<SnapshotPixels>> {
    let pool = assets.resources.new_pool("model preview", true);
    let file = entry.descriptor(pool.project())?;
    let options = LoadOptions { kinds: Kinds::of(Kind::Model), hidden: true, ..Default::default() };
    let handle = pool.find::<ModelResource>(&file.name());
    let _hold = handle.acquire();
    let load = pool.load_assets([&file], &options, true);
    let deadline = Instant::now() + Duration::from_secs(120);
    while !load.wait(Duration::from_millis(50)) {
        cx.check()?;
        if Instant::now() >= deadline {
            return Err(AppError::internal("The model preview did not finish loading"));
        }
    }
    cx.check()?;
    if !handle.is_loaded() {
        return Ok(None);
    }
    draw::render(cx, assets, MeshSource::resource(&handle), RESOLUTION, draw::MODEL_ANGLE)
}

/// A missing or empty model is cached as unavailable. Cancellation and graphics errors are retryable.
pub fn model(cx: &TaskContext, entry: &ModelPreviewEntry) -> Result<Option<Arc<SnapshotPixels>>> {
    let cache = cache(cx)?;
    let mut state = loop {
        cx.check()?;
        if let Some(locked) = cache.try_lock_for(Duration::from_millis(50)) {
            break locked;
        }
    };
    let mut key = entry.clone();
    key.id.make_ascii_lowercase();
    if let Some(map) = &mut key.map_id {
        map.make_ascii_lowercase();
    }
    if let Some(value) = state.pixels.get(&key) {
        return Ok(value.clone());
    }
    let assets = Assets::acquire(cx)?;
    state.assets = Some(assets.clone());
    let pixels = loaded(cx, &assets, entry)?.map(Arc::new);
    cx.check()?;
    state.put(key, pixels.clone());
    Ok(pixels)
}

/// Draw arbitrary indexed triangles with flat shading. Used by tools that build new collision meshes.
pub fn mesh(
    cx: &TaskContext,
    positions: &[Vector3],
    indices: &[u32],
    color: Color,
    size: u32,
) -> Result<SnapshotPixels> {
    if size == 0 || size > 4096 || indices.is_empty() || !indices.len().is_multiple_of(3) {
        return Err(AppError::invalid("A mesh preview needs triangles and a valid size"));
    }
    let mut triangles = Vec::with_capacity(indices.len());
    for &index in indices {
        let point = positions
            .get(index as usize)
            .filter(|v| v.x.is_finite() && v.y.is_finite() && v.z.is_finite())
            .ok_or_else(|| AppError::invalid("Invalid mesh preview vertex"))?;
        triangles.push(*point);
    }
    let assets = Assets::acquire(cx)?;
    let part = Surface::triangles(&triangles, color)
        .upload(&assets.card.resources, 0, true, false)
        .map_err(|error| AppError::internal(error.to_string()))?;
    draw::render(cx, &assets, MeshSource::parts([part]), size, draw::MESH_ANGLE)?
        .ok_or_else(|| AppError::invalid("The mesh has no visible triangles"))
}

struct Models;

fn required(cx: &TaskContext, entry: &ModelPreviewEntry) -> Result<Arc<SnapshotPixels>> {
    model(cx, entry)?.ok_or_else(|| AppError::not_found(format!("No visible model was loaded for {}", entry.id)))
}

fn scaled(source: &SnapshotPixels, size: u32) -> Result<Picture> {
    let side = size.max(1);
    if source.width.max(source.height) <= side {
        return Ok(Picture { width: source.width, height: source.height, rgba: source.rgba.clone() });
    }
    let invalid = |err: sb_texture::CodecError| AppError::invalid(err.to_string());
    let image =
        Image::new(DxgiFormat::R8G8B8A8_UNORM, source.width as usize, source.height as usize, source.rgba.clone())
            .map_err(invalid)?;
    let image = resize(&image, side as usize, side as usize).map_err(invalid)?;
    Ok(Picture { width: side, height: side, rgba: image.into_pixels() })
}

impl Thumbnails for Models {
    fn picture(&self, cx: &TaskContext, subject: &PictureOf, size: u32) -> Result<Option<Picture>> {
        let PictureOf::Model { path } = subject else { return Ok(None) };
        let Some(entry) = ModelPreviewEntry::from_path(path) else { return Ok(None) };
        let source = required(cx, &entry)?;
        scaled(&source, size).map(Some)
    }
}

pub fn register(r: &mut Registry) {
    r.service::<dyn Thumbnails>(Arc::new(Models));
    r.task("viewport/model-thumbnail", |cx, entry: ModelPreviewEntry| required(&cx, &entry)?.png().map(Bytes));
    r.edit("viewport/clear-thumbnails", |project, (): ()| clear(project));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_map_folders_are_resolved_without_treating_paths_as_ids() {
        let entry = ModelPreviewEntry::from_path("/map/m10_00_00_00/model/m1234.flver.dcx").unwrap();
        assert_eq!(entry.id, "m1234");
        assert_eq!(entry.map_id.as_deref(), Some("m10_00_00_00"));
        assert_eq!(ModelPreviewEntry::from_path("AEG001_065").unwrap().kind, ModelPreviewKind::Asset);
        assert!(ModelPreviewEntry::from_path("m1234").is_none());
        let of = |path| ModelPreviewEntry::from_path(path).map(|entry| (entry.id, entry.kind, entry.map_id));
        let is = |id: &str, kind, map: Option<&str>| Some((id.to_owned(), kind, map.map(str::to_owned)));
        assert_eq!(of("/chr/C1000.chrbnd.dcx"), is("c1000", ModelPreviewKind::Character, None));
        assert_eq!(of(r"CHR\C1000.chrbnd.dcx"), of("c1000"));
        assert_eq!(of("asset/aeg/aeg099/aeg099_001.geombnd.dcx"), is("aeg099_001", ModelPreviewKind::Asset, None));
        assert_eq!(of("/obj/o1000.objbnd"), is("o1000", ModelPreviewKind::Asset, None));
        let piece = of("/map/m10_00_00_00/m10_00_00_00_000100.mapbnd.dcx");
        assert_eq!(piece, is("m10_00_00_00_000100", ModelPreviewKind::MapPiece, Some("m10_00_00_00")));
        for path in ["/parts/am_m_1000.partsbnd", "/c1000.flver", "/menu/c1000.tpf", "", "/chr/"] {
            assert_eq!(of(path), None, "{path}");
        }
    }

    #[test]
    fn smaller_pictures_mix_neighbouring_pixels() {
        let image = SnapshotPixels {
            width: 2,
            height: 2,
            rgba: vec![0, 0, 0, 255, 0, 100, 0, 255, 100, 0, 0, 255, 100, 100, 200, 255],
        };
        assert_eq!(scaled(&image, 1).unwrap().rgba, [50, 50, 50, 255]);
        assert_eq!(scaled(&image, 3).unwrap().rgba, image.rgba);
    }

    #[test]
    fn fifo_evicts_both_available_and_unavailable_results() {
        let mut cache = Cache::default();
        let present = Arc::new(SnapshotPixels { width: 1, height: 1, rgba: vec![0; 4] });
        let key = |i| ModelPreviewEntry { id: format!("c{i}"), kind: ModelPreviewKind::Character, map_id: None };
        for i in 0..CAPACITY + 2 {
            cache.put(key(i), (i % 2 == 0).then(|| present.clone()));
        }
        assert_eq!(cache.pixels.len(), CAPACITY);
        assert!(!cache.pixels.contains_key(&key(0)));
        assert!(!cache.pixels.contains_key(&key(1)));
        assert!(cache.pixels.contains_key(&key(2)));
    }
}
