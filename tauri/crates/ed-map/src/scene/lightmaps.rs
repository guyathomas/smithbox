//! Dominant lighting for DS3 and Bloodborne. The BTAB selects an atlas and
//! UV transform for each map piece, with the first row of a part taking priority.
//! The texture loader keeps the HDR scale, so no second read of the BXF is needed.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use sb_assets::BtabEntry;
use sb_contract::{AppError, ProjectType, Result, TaskContext};
use sb_io::{Vector3, Vector4};
use sb_project::locators::{textures::dol_lightmaps, ResourceDescriptor};
use sb_render::lighting::{LightmapBinding, LightmapGlobals, LightmapRecord, LightmapTable};
use sb_render::resources::{Kind, Kinds, LoadOptions, Use};
use sb_render::scene_pipeline::{Features, LightingProfile, MapLighting};
use sb_render::textures::{TextureKind, TextureResource};
use sb_settings::ViewportSettings;
use sb_viewport::ObjectKind;

use super::{failed, irradiance::Provider, snapshot::Object};
use crate::session::{EntityKind, FileKind, OpenMap};

#[derive(PartialEq)]
pub(super) struct Map {
    name: String,
    pieces: BTreeMap<u32, Piece>,
}

#[derive(PartialEq)]
struct Piece {
    pair: [String; 2],
    uv: Vector4,
}

fn code(map: &str) -> Option<String> {
    let map = map.get(..12)?;
    let digits = map.get(1..)?.replace('_', "");
    (map.starts_with(['m', 'M']) && digits.len() == 8 && digits.bytes().all(|c| c.is_ascii_digit())).then_some(digits)
}

impl Piece {
    fn new(code: &str, model: &str, entry: Option<&BtabEntry>) -> Self {
        let prefix = format!("{code}_{}_gi_0000_00_dol_", model.to_ascii_lowercase());
        let suffix = entry.map_or_else(String::new, |e| format!("_atlas{:03}", e.atlas_id));
        Self {
            pair: [format!("{prefix}00{suffix}"), format!("{prefix}01{suffix}")],
            uv: entry.map_or(Vector4::new(1., 1., 0., 0.), |e| {
                Vector4::new(e.uv_scale.x, e.uv_scale.y, e.uv_offset.x, e.uv_offset.y)
            }),
        }
    }
}

impl Map {
    /// In a read-only backdrop the identity is the MSB part index.
    pub fn for_preview(
        name: &str,
        file: &sb_maps::read::MapFile,
        backdrop: &super::backdrop::Backdrop,
        rows: &[BtabEntry],
    ) -> Option<Arc<Self>> {
        let code = code(name)?;
        let mut entries = HashMap::new();
        for row in rows.iter().filter(|row| !row.part_name.is_empty()) {
            entries.entry(row.part_name.to_lowercase()).or_insert(row);
        }
        let pieces = backdrop
            .parts
            .iter()
            .filter(|part| part.piece)
            .filter_map(|part| {
                let model = super::backdrop::model(file.parts().entry(part.index)?)?;
                let entry = entries.get(&part.name.to_lowercase()).copied();
                Some((u32::try_from(part.index).ok()?, Piece::new(&code, &model, entry)))
            })
            .collect();
        Some(Arc::new(Self { name: name.to_owned(), pieces }))
    }

    pub fn of(game: ProjectType, map: &OpenMap, items: &BTreeMap<u32, Arc<Object>>) -> Option<Arc<Self>> {
        if !LightingProfile::of(game).has_dol_lightmaps {
            return None;
        }
        let code = code(map.name())?;
        let variant = map
            .files()
            .iter()
            .filter(|file| file.kind == FileKind::BTAB)
            .filter_map(|f| f.node)
            .min_by_key(|&node| !map.name_of(node).contains("_0000"));
        let mut entries = HashMap::new();
        if let Some(parent) = variant {
            for (_, entity) in map.of_kind(EntityKind::LightAtlas).filter(|(_, e)| e.parent() == Some(parent)) {
                if let Some(row) = entity.data().downcast_ref::<BtabEntry>().filter(|e| !e.part_name.is_empty()) {
                    entries.entry(row.part_name.to_lowercase()).or_insert(row);
                }
            }
        }
        let pieces = items
            .iter()
            .filter_map(|(&id, item)| {
                if item.kind != ObjectKind::MapPiece {
                    return None;
                }
                let model = item.model.as_deref().filter(|m| !m.is_empty())?;
                let entry = entries.get(&map.name_of(id).to_lowercase()).copied();
                Some((id, Piece::new(&code, model, entry)))
            })
            .collect();
        Some(Arc::new(Self { name: map.name().to_string(), pieces }))
    }
}

#[derive(Clone)]
pub(super) struct Binding(pub Arc<LightmapBinding>);

impl PartialEq for Binding {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

pub(super) struct Bindings {
    table: LightmapTable,
    bindings: BTreeMap<u32, Binding>,
    _textures: HashMap<String, (Use, Arc<TextureResource>)>,
}

impl Bindings {
    pub fn binding(&self, id: u32) -> Option<Binding> {
        self.bindings.get(&id).cloned()
    }

    pub fn start(&self, game: ProjectType, settings: &ViewportSettings, light: Option<&MapLighting>) -> u32 {
        let scale = LightingProfile::of(game).lightmap_scale * settings.Viewport_Map_Lightmap_Intensity.max(0.);
        self.table.set_globals(LightmapGlobals {
            sharpness_offset: light.map_or(0., |l| l.dominant_sharpness_offset),
            color: light.map_or(Vector3::ONE, |l| l.dominant_color) * scale,
            missing_light: if game == ProjectType::BB { 0.25 } else { 0. },
        });
        self.table.start()
    }
}

#[derive(Default, PartialEq, Clone)]
pub(super) struct Key {
    maps: Vec<Arc<Map>>,
}

impl Key {
    pub fn of(features: Features, settings: &ViewportSettings, maps: impl Iterator<Item = Arc<Map>>) -> Self {
        let enabled = settings.Viewport_Map_Lightmaps && !features.map_lights_only;
        if enabled {
            Self { maps: maps.collect() }
        } else {
            Self::default()
        }
    }
}

#[derive(Default)]
pub(super) struct Bank {
    held: Option<(Key, Arc<Bindings>)>,
}

impl Bank {
    pub fn load(
        &mut self,
        cx: &TaskContext,
        scene: Provider<'_>,
        key: &Key,
        reload: bool,
    ) -> Result<Option<Arc<Bindings>>> {
        if key.maps.is_empty() {
            self.held = None;
            return Ok(None);
        }
        if let Some((prior, maps)) = &self.held {
            if !reload && prior == key {
                return Ok(Some(maps.clone()));
            }
        }
        let mut requests = HashSet::new();
        for map in &key.maps {
            if let Some(archive) = dol_lightmaps(&map.name) {
                for piece in map.pieces.values() {
                    for name in &piece.pair {
                        requests.insert(ResourceDescriptor { asset_name: Some(name.clone()), ..archive.clone() });
                    }
                }
            }
        }
        let pool = scene.assets.resources.default_pool();
        let options = LoadOptions { reload, kinds: Kinds::of(Kind::Texture), ..Default::default() };
        let load = pool.load_assets(&requests, &options, true);
        while !load.wait(Duration::from_millis(100)) {
            cx.check()?;
            if !scene.stage.viewport.is_open() {
                return Err(AppError::not_found("The map viewport is closed"));
            }
        }
        cx.check()?;
        let textures: HashMap<_, _> = requests
            .into_iter()
            .filter_map(|asset| {
                let name = asset.asset_name?;
                let handle = pool.find::<TextureResource>(&name);
                let keep = handle.acquire();
                let resource = handle.get()?;
                (resource.slot.kind() == TextureKind::D2).then_some((name, (keep, resource)))
            })
            .collect();
        let table = LightmapTable::new(&scene.stage.card.resources).map_err(failed)?;
        let mut bindings = BTreeMap::new();
        for (&id, piece) in key.maps.iter().flat_map(|map| &map.pieces) {
            let Some((_, color)) = textures.get(&piece.pair[0]) else {
                continue;
            };
            let Some((_, direction)) = textures.get(&piece.pair[1]) else {
                continue;
            };
            let record = LightmapRecord::new(
                color.slot.index(),
                direction.slot.index(),
                piece.uv,
                color.hdr_scale.unwrap_or(Vector3::ONE),
            );
            if let Some(entry) = table.add(&record) {
                bindings.insert(id, Binding(Arc::new(LightmapBinding::One(entry))));
            }
        }
        let result = Arc::new(Bindings { table, bindings, _textures: textures });
        self.held = Some((key.clone(), result.clone()));
        Ok(Some(result))
    }
}

#[test]
fn atlas_and_own_textures_share_the_map_code_but_not_the_uv_transform() {
    use sb_io::Vector2;
    let code = code("m30_01_00_01").unwrap();
    let btab = BtabEntry {
        atlas_id: 32,
        uv_scale: Vector2::new(0.25, 0.5),
        uv_offset: Vector2::new(0.125, 0.75),
        ..Default::default()
    };
    let atlas = Piece::new(&code, "m3000B0", Some(&btab));
    assert_eq!(atlas.uv, Vector4::new(0.25, 0.5, 0.125, 0.75));
    assert_eq!(atlas.pair[0], "30010001_m3000b0_gi_0000_00_dol_00_atlas032");
    assert_eq!(atlas.pair[1], "30010001_m3000b0_gi_0000_00_dol_01_atlas032");
    let own = Piece::new(&code, "m3000B0", None);
    assert_eq!(own.uv, Vector4::new(1., 1., 0., 0.));
    assert_eq!(own.pair[1], "30010001_m3000b0_gi_0000_00_dol_01");
}
