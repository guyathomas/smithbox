use sb_contract::{AppError, Changes, Project, Registry, Result, TaskContext};
use sb_fields::Value;
use sb_project::project_model::ProjectModel;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::add::Added;
use super::commands::run;
use super::light_atlas::{atlas_entries, atlas_files, part_of};
use super::names::model_of;
use super::new_atlas_entry::{add_atlas_entry, atlas_regions, bake_of, can_add_atlas_entry, NewAtlasEntry};
use crate::lighting::lightmaps::{area_of, AreaLightmaps};
use crate::session::MapSession;

pub(super) fn register(r: &mut Registry) {
    r.query("map/light-atlas/files", files);
    r.task("map/light-atlas/textures", |cx, target| textures(&cx, target, None));
    r.query("map/light-atlas/regions", regions);
    r.task("map/light-atlas/apply", apply);
    r.edit("map/light-atlas/add-entry", |project, args: AddAtlasEntry| {
        let AddAtlasEntry { part, file, atlas_id, region_of, model } = args;
        run(project, |project| {
            if let Some(model) = model {
                let map = project.parts.get::<MapSession>()?.map_of(part)?;
                if model_of(map, part).as_deref() != Some(&model) {
                    return Err(AppError::conflict("The part's model changed. Choose the light atlas again."));
                }
            }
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
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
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

#[derive(Debug, Deserialize, TS)]
struct AtlasTarget {
    part: u32,
    file: u32,
}

#[derive(Debug, Serialize, TS)]
struct AtlasTextures {
    model: String,
    ids: Vec<i32>,
}

fn textures(cx: &TaskContext, args: AtlasTarget, expected: Option<&AtlasChoice>) -> Result<AtlasTextures> {
    let (project, name, model, bake) = cx.read(|project| {
        if let Some(choice) = expected {
            choice.check(project)?;
        }
        let map = project.parts.get::<MapSession>()?.map_of(args.part)?;
        if !can_add_atlas_entry(map, args.part) || !atlas_files(map).any(|file| file == args.file) {
            return Err(AppError::invalid("The part and file must belong to the same map with light atlases"));
        }
        let model = model_of(map, args.part).unwrap_or_default();
        let bake = bake_of(&map.name_of(args.file)).to_owned();
        Ok((project.parts.get::<ProjectModel>()?.clone(), map.name().to_owned(), model, bake))
    })?;
    let ids = match area_of(&name) {
        Some(area) if !model.is_empty() => {
            let catalog = AreaLightmaps::catalog(&project, area)?;
            cx.check()?;
            catalog.atlas_ids(&name, &model, &bake).into_iter().collect()
        }
        _ => Vec::new(),
    };
    Ok(AtlasTextures { model, ids })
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
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, TS)]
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

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AddAtlasEntry {
    pub part: u32,
    /// Model whose baked textures the picker showed, if known.
    pub model: Option<String>,
    /// The node of the light atlas file.
    pub file: u32,
    /// The number of the texture.
    pub atlas_id: i32,
    /// An entry of the file with the place in the texture to use. Null for the whole texture.
    pub region_of: Option<u32>,
}

/// What the picker displayed. A file or region can change without its node changing.
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct AtlasChoice {
    part: u32,
    model: String,
    file: AtlasFile,
    atlas_id: i32,
    /// Null means the whole texture.
    region: Option<AtlasRegion>,
}

impl AtlasChoice {
    fn check(&self, project: &Project) -> Result<()> {
        let map = project.parts.get::<MapSession>()?.map_of(self.part)?;
        if model_of(map, self.part).as_deref() != Some(&self.model)
            || !files(project, OfPart { part: self.part })?.contains(&self.file)
        {
            return Err(AppError::conflict("The model or light atlas file changed. Review the atlas again."));
        }
        if let Some(region) = &self.region {
            let atlas = OfAtlas { part: self.part, file: self.file.node, atlas_id: self.atlas_id };
            if !regions(project, atlas)?.contains(region) {
                return Err(AppError::conflict("The light atlas region changed. Review the region again."));
            }
        }
        Ok(())
    }
}

/// Unlike a direct entry edit, the picker can only apply an available texture. Read its catalog
/// outside the project lock and recheck the live BTAB after the read and any pending field preview.
fn apply(cx: TaskContext, choice: AtlasChoice) -> Result<Option<Changes>> {
    let target = AtlasTarget { part: choice.part, file: choice.file.node };
    if !textures(&cx, target, Some(&choice))?.ids.contains(&choice.atlas_id) {
        return Err(AppError::conflict("The light atlas texture is no longer available. Choose another texture."));
    }
    cx.edit(|project| {
        run(project, |project| {
            choice.check(project)?;
            let entry = NewAtlasEntry {
                part: choice.part,
                file: choice.file.node,
                atlas_id: choice.atlas_id,
                region_of: choice.region.as_ref().map(|region| region.entry),
            };
            Ok(add_atlas_entry(project, &entry)?.map(|added| added.step))
        })
    })
}
