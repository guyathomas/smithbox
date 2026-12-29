//! Inspect selected LOD-0 triangles and produce a GRASS sidecar in one
//! undo step. No model geometry crosses the webview boundary.
pub mod build;
#[cfg(test)]
mod oracle;

use crate::model_core::{
    self, can_have_grass, edit_sidecar, has_grass, ModelBank, ModelDoc, ModelViews, ObjectKind, Source,
};
use sb_assets::flver::flver2::Flver2;
use sb_contract::{AppError, DocId, Project, ProjectType, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_mapfiles::grass::Grass;
use sb_project::project_model::names::pure_file_name;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};
use ts_rs::TS;

#[derive(Deserialize, TS, Copy, Clone)]
struct Inspect {
    view: u32,
    id: DocId,
    angle: f32,
}

#[derive(Serialize, TS)]
struct Counts {
    vertices: usize,
    faces: usize,
    volumes: usize,
}
impl From<&Grass> for Counts {
    fn from(g: &Grass) -> Self {
        Self { vertices: g.vertices.len(), faces: g.faces.len(), volumes: g.bounding_volume_hierarchy.len() }
    }
}
#[derive(Serialize, TS)]
struct MeshInfo {
    object: u32,
    material: String,
    total: usize,
    kept: usize,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct Overview {
    id: DocId,
    version: u32,
    name: String,
    angle: f32,
    unavailable: Option<String>,
    file: String,
    created: bool,
    existing: Option<Counts>,
    world_tile: bool,
    meshes: Vec<MeshInfo>,
}

#[derive(Deserialize, TS)]
struct Make {
    request: Inspect,
    version: u32,
    meshes: Vec<u32>,
    densities: [f32; 6],
}
fn changed() -> AppError {
    AppError::conflict("The model changed. Review the grass meshes and try again.")
}

struct Input {
    page: Overview,
    mesh_ids: Vec<u32>,
    model: Arc<Flver2>,
}

impl Inspect {
    fn doc(self, p: &Project) -> Result<&ModelDoc> {
        let active = p.parts.get::<ModelViews>()?.get(self.view)?;
        if active.loading().is_some() || active.model() != Some(self.id) {
            return Err(changed());
        }
        p.parts.get::<ModelBank>()?.open(self.id)
    }

    fn read(self, p: &Project) -> Result<Input> {
        if !(0.0..=180.).contains(&self.angle) {
            return Err(AppError::invalid("Grass slope must be between 0 and 180 degrees"));
        }
        let doc = self.doc(p)?;
        let game = Source::of(p)?.game();
        let container = p.parts.get::<ModelBank>()?.container(doc.container)?;
        let unavailable = if !has_grass(game) {
            Some(model_core::text(p, "MODEL_GrassBuilder_Unsupported_Game", &[]))
        } else if !can_have_grass(container, game) {
            let key = match game {
                ProjectType::SDT => "MODEL_GrassBuilder_Not_Holder_SDT",
                ProjectType::AC6 => "MODEL_GrassBuilder_Not_Holder_AC6",
                _ => "MODEL_GrassBuilder_Not_Holder",
            };
            Some(model_core::text(p, key, &[&doc.name]))
        } else {
            None
        };
        let name = doc.name.to_ascii_lowercase();
        let world_tile = matches!(game, ProjectType::ER | ProjectType::NR)
            && container.has_end(".mapbnd.dcx")
            && (name.starts_with("m60_") || game == ProjectType::ER && name.starts_with("m61_"));
        let grass = doc.grass();
        let path = grass.and_then(|g| g.file());
        let file = format!("{}.grass", path.as_deref().map(pure_file_name).unwrap_or(&doc.name));
        Ok(Input {
            page: Overview {
                id: self.id,
                version: p.documents().version(self.id).ok_or_else(changed)?,
                name: doc.name.clone(),
                angle: self.angle,
                unavailable,
                file,
                created: grass.is_some_and(|g| g.is_new()),
                existing: grass.map(|g| Counts::from(g.data.as_ref())),
                world_tile,
                meshes: Vec::new(),
            },
            mesh_ids: doc.objects(ObjectKind::Mesh).to_vec(),
            model: doc.flver().clone(),
        })
    }

    fn check(self, p: &Project, input: &Input) -> Result<()> {
        let doc = self.doc(p)?;
        if p.documents().version(self.id) != Some(input.page.version)
            || !Arc::ptr_eq(doc.flver(), &input.model)
            || doc.objects(ObjectKind::Mesh) != input.mesh_ids
        {
            return Err(changed());
        }
        Ok(())
    }
}

fn inspect(cx: TaskContext, request: Inspect) -> Result<Overview> {
    let mut input = cx.read(|p| request.read(p))?;
    if input.page.unavailable.is_none() {
        for (&object, mesh) in input.mesh_ids.iter().zip(&input.model.meshes) {
            cx.check()?;
            let triangles = build::triangles(mesh);
            let material =
                input.model.materials.get(mesh.material_index as usize).map(|m| m.name.clone()).unwrap_or_default();
            input.page.meshes.push(MeshInfo {
                object,
                material,
                total: triangles.len(),
                kept: build::count(&triangles, request.angle),
            });
        }
        cx.read(|p| request.check(p, &input))?;
    }
    Ok(input.page)
}

fn make(cx: TaskContext, args: Make) -> Result<Counts> {
    let Make { request, version, meshes, densities } = args;
    let input = cx.read(|p| request.read(p))?;
    if let Some(message) = &input.page.unavailable {
        return Err(AppError::unsupported(message.clone()));
    }
    if version != input.page.version {
        return Err(changed());
    }
    if !densities.iter().any(|&d| d > 0.) {
        return Err(AppError::invalid("Set a density on at least one slot"));
    }
    let mut selected = meshes.iter().copied().collect::<HashSet<_>>();
    if selected.is_empty() || selected.len() != meshes.len() {
        return Err(AppError::invalid("Choose one or more unique meshes"));
    }
    // Merge in FLVER order, independent of which checkbox was clicked first.
    let stream = input
        .mesh_ids
        .iter()
        .zip(&input.model.meshes)
        .filter_map(|(id, mesh)| selected.remove(id).then_some(mesh))
        .flat_map(build::triangles);
    let grass = build::build(stream, request.angle, densities, || cx.check())?;
    if !selected.is_empty() {
        return Err(changed());
    }
    if grass.faces.is_empty() {
        return Err(AppError::invalid("No triangles remain at this slope"));
    }
    build::check(&grass)?;
    let counts = Counts::from(&grass);
    cx.check()?;
    cx.edit(|p| {
        request.check(p, &input)?;
        let key =
            if input.page.existing.is_some() { "MODEL_History_Grass_Rebuild" } else { "MODEL_History_Grass_Build" };
        let description = model_core::text(p, key, &[&input.page.name]);
        edit_sidecar(p, request.view, request.id, grass, description)
    })?;
    Ok(counts)
}

pub fn register(registry: &mut Registry) {
    registry.query("model/grass/available", |p, _: ()| Ok(has_grass(Source::of(p)?.game())));
    registry.task("model/grass/inspect", inspect);
    registry.task("model/grass/build", make);
}
