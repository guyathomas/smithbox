use std::collections::HashSet;
use std::sync::Arc;

use sb_assets::BtabEntry;
use sb_contract::{AppError, Project, Result};
use sb_fields::Value;
use sb_io::Vector2;
use sb_maps::read::MapFile;
use sb_settings::Localization;

use super::add::Added;
use super::light_atlas::{atlas_files, can_have_entries, model_in_name, part_of};
use super::names::model_of;
use super::places::{Place, Placing};
use super::step::{Change, MapStep};
use super::texts;
use crate::session::{EntityData, EntityKind, MapSession, OpenMap};

/// An entry for a part, so that the game lights it with a texture that there is already
/// (`LightAtlasEntryCreator.Add`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewAtlasEntry {
    pub part: u32,
    /// The node of the light atlas file.
    pub file: u32,
    /// The number of the texture. The light maps of the map say which ones the model has.
    pub atlas_id: i32,
    /// An entry of the file that uses the place in the texture that this one is for, such as one of the
    /// [`atlas_regions`]. `None` for the whole texture.
    pub region_of: Option<u32>,
}

/// Whether the user can give a part an entry: only Bloodborne and Dark Souls III have such light maps.
pub fn can_add_atlas_entry(map: &OpenMap, part: u32) -> bool {
    matches!(map.rest().as_ref(), MapFile::BB(_) | MapFile::DS3(_))
        && atlas_files(map).next().is_some()
        && can_have_entries(map, part)
}

/// The bake that a light atlas file is for, by its name: `m30_00_00_00_0001` is for `0001`. The game uses `0000`, and
/// so does a file without one in its name.
pub fn bake_of(file_name: &str) -> &str {
    match file_name.rsplit_once('_') {
        Some((_, bake)) if bake.len() == 4 && bake.bytes().all(|digit| digit.is_ascii_digit()) => bake,
        _ => "0000",
    }
}

/// The entries of a light atlas file for the model of a part in one of the textures. A new entry can have the same
/// region as one of them, by default the last.
pub fn atlas_regions(map: &OpenMap, file: u32, part: u32, atlas_id: i32) -> Result<Vec<u32>> {
    let model = model_of(map, part);
    let is_in_atlas = |entry: &u32| {
        matches!(map.value(*entry, "AtlasID"), Ok(Value::I32(id)) if id == atlas_id) && has_model(map, *entry, &model)
    };
    Ok(entries_of(map, file)?.iter().copied().filter(is_in_atlas).collect())
}

fn entries_of(map: &OpenMap, file: u32) -> Result<&[u32]> {
    if atlas_files(map).any(|node| node == file) {
        return Ok(map.entity(file)?.children());
    }
    Err(AppError::invalid("This is no light atlas file of the map"))
}

fn has_model(map: &OpenMap, entry: u32, model: &Option<String>) -> bool {
    model.is_some() && model_in_name(&part_of(map, entry)) == model.as_deref()
}

/// Adds an entry behind the last one of the same model, and selects it (`LightAtlasEntryAddAction`). A part that has
/// one already gets another one, but the game only reads one.
pub fn add_atlas_entry(project: &Project, new: &NewAtlasEntry) -> Result<Option<Added>> {
    let map = project.parts.get::<MapSession>()?.map_of(new.part)?;
    if !can_add_atlas_entry(map, new.part) {
        return Err(AppError::invalid("Only map pieces and objects of a map with light atlases can have an entry"));
    }
    let entries = entries_of(map, new.file)?;
    // A direct edit may copy coordinates from another texture in this BTAB.
    // The picker checks that the reviewed model and texture still match.
    if new.region_of.is_some_and(|region| !entries.contains(&region)) {
        return Err(AppError::invalid("The region is in another light atlas file"));
    }
    let model = model_of(map, new.part);
    let last = entries.iter().copied().rfind(|entry| has_model(map, *entry, &model));
    let vector = |field, default: f32| match new.region_of.map(|region| map.value(region, field)) {
        Some(Ok(Value::Vector2(vector))) => vector,
        _ => Vector2::new(default, default),
    };
    // The game doesn't go by the material, so that of any entry of the model does
    let material_name = match new.region_of.or(last).map(|entry| map.value(entry, "MaterialName")) {
        Some(Ok(Value::String(name))) => name,
        _ => String::new(),
    };
    let entry = BtabEntry {
        part_name: map.name_of(new.part).into_owned(),
        material_name,
        atlas_id: new.atlas_id,
        uv_offset: vector("UVOffset", 0.0),
        uv_scale: vector("UVScale", 1.0),
    };

    let id = project.new_id();
    let mut placing = Placing::new(map);
    let data = EntityData::Object(Arc::new(entry));
    placing.add(id, EntityKind::LightAtlas, data, Place::End, (new.file, last.map_or(Place::End, Place::After)));
    let changes = vec![Change::Insert { map: map.id(), objects: placing.finish(&HashSet::new()) }];
    let words = project.shared.get::<Localization>();
    let name = words.format("MAP_History_Add", &[&texts::name_loose(project, &[""])]);
    let step = MapStep::new(map.view(), changes, name).map(|step| step.selecting(vec![id], Vec::new()));
    Ok(step.map(|step| Added { step, objects: vec![id] }))
}
