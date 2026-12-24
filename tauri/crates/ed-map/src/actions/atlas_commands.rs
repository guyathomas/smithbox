use sb_contract::{Project, Registry, Result};
use sb_fields::Value;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::add::Added;
use super::commands::run;
use super::light_atlas::{atlas_entries, atlas_files, part_of};
use super::new_atlas_entry::{add_atlas_entry, atlas_regions, bake_of, can_add_atlas_entry, NewAtlasEntry};
use crate::session::MapSession;

pub(super) fn register(r: &mut Registry) {
    r.query("map/light-atlas/files", files);
    r.query("map/light-atlas/regions", regions);
    r.edit("map/light-atlas/add-entry", |project, args: AddAtlasEntry| {
        let AddAtlasEntry { part, file, atlas_id, region_of } = args;
        run(project, |project| {
            let added = add_atlas_entry(project, &NewAtlasEntry { part, file, atlas_id, region_of })?;
            Ok(added.map(|Added { step, .. }| step))
        })
    });
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfPart {
    pub part: u32,
}

/// A light atlas file that a part can get an entry in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AtlasFile {
    pub node: u32,
    pub name: String,
    /// The number of the light maps that it is for. The game uses `0000`, so that is the one to offer first.
    pub bake: String,
    /// The part has an entry in it already. The game only reads one.
    pub has_entry: bool,
}

/// None when such a part can't have an entry.
fn files(project: &Project, args: OfPart) -> Result<Vec<AtlasFile>> {
    let map = project.parts.get::<MapSession>()?.map_of(args.part)?;
    if !can_add_atlas_entry(map, args.part) {
        return Ok(Vec::new());
    }
    let own = atlas_entries(map, &map.name_of(args.part));
    let file = |node: u32| {
        let name = map.name_of(node).into_owned();
        let has_entry = own.iter().any(|entry| map.entity(*entry).is_ok_and(|entry| entry.parent() == Some(node)));
        AtlasFile { node, bake: bake_of(&name).to_owned(), name, has_entry }
    };
    Ok(atlas_files(map).map(file).collect())
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OfAtlas {
    pub part: u32,
    pub file: u32,
    /// The number of the texture.
    pub atlas_id: i32,
}

/// The place in a texture that another entry uses. The last of the model is the one to offer first.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AtlasRegion {
    pub entry: u32,
    pub part_name: String,
    pub offset: [f32; 2],
    pub scale: [f32; 2],
}

fn regions(project: &Project, args: OfAtlas) -> Result<Vec<AtlasRegion>> {
    let map = project.parts.get::<MapSession>()?.map_of(args.part)?;
    let vector = |entry: u32, field: &str| match map.value(entry, field) {
        Ok(Value::Vector2(vector)) => [vector.x, vector.y],
        _ => [0.0; 2],
    };
    let region = |entry: u32| AtlasRegion {
        entry,
        part_name: part_of(map, entry),
        offset: vector(entry, "UVOffset"),
        scale: vector(entry, "UVScale"),
    };
    Ok(atlas_regions(map, args.file, args.part, args.atlas_id)?.into_iter().map(region).collect())
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AddAtlasEntry {
    pub part: u32,
    /// The node of the light atlas file.
    pub file: u32,
    /// The number of the texture.
    pub atlas_id: i32,
    /// An entry of the file with the place in the texture to use. Null for the whole texture.
    pub region_of: Option<u32>,
}
