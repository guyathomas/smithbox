//! Actions on the geometry of meshes.

use std::collections::HashSet;

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, ProjectType, Result};
use sb_io::Matrix4x4;
use sb_project::project_model::ProjectModel;

use super::describe::of_objects;
use super::fields::gone;
use super::mesh_transform::{self, MeshGeometry, MovedMeshes};
use crate::model_core::{ModelBank, ModelDoc, ObjectKind};

/// Moves, turns and scales meshes in the space of the model (`MeshTransformAction.cs`).
pub struct MoveMeshes {
    doc: DocId,
    meshes: Vec<u32>,
    movement: Matrix4x4,
    game: ProjectType,
    moved: Option<MovedMeshes>,
    description: Description,
}

/// Puts other geometry into a mesh, such as that of the game (`MeshGeometryRevertAction.cs`).
pub struct ReplaceGeometry {
    doc: DocId,
    mesh: u32,
    /// The other one while it is in the mesh.
    geometry: MeshGeometry,
    description: Description,
}

impl MoveMeshes {
    /// `None` without a mesh.
    pub fn new(project: &Project, doc: DocId, meshes: &[u32], movement: Matrix4x4) -> Result<Option<Self>> {
        let model = project.parts.get::<ModelBank>()?.open(doc)?;
        let mut seen = HashSet::new();
        let is_new = |object: &u32| model.index(ObjectKind::Mesh, *object).is_some() && seen.insert(*object);
        let meshes: Vec<_> = meshes.iter().copied().filter(is_new).collect();
        if meshes.is_empty() {
            return Ok(None);
        }
        let description = of_objects(project, "MODEL_History_Transform", model, &meshes);
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        Ok(Some(Self { doc, meshes, movement, game, moved: None, description }))
    }

    fn changes(&self) -> Changes {
        Changes { docs: vec![self.doc], ids: ChangedIds::These(self.meshes.clone()), reveal: None }
    }

    fn swap(&mut self, model: &mut ModelDoc) {
        if let Some(moved) = &mut self.moved {
            moved.swap(model.flver_mut());
        }
    }
}

impl Action for MoveMeshes {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let model = project.parts.get_mut::<ModelBank>()?.open_mut(self.doc)?;
        if redo {
            self.swap(model);
            return Ok(self.changes());
        }
        let index = |mesh: &u32| model.index(ObjectKind::Mesh, *mesh);
        let meshes: Option<Vec<_>> = self.meshes.iter().map(index).collect();
        let meshes = meshes.ok_or_else(gone)?;
        self.moved = Some(mesh_transform::apply(model.flver_mut(), &meshes, &self.movement, self.game));
        Ok(self.changes())
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project.parts.get_mut::<ModelBank>()?.open_mut(self.doc)?);
        Ok(self.changes())
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

impl ReplaceGeometry {
    pub fn new(project: &Project, doc: DocId, mesh: u32, geometry: MeshGeometry) -> Result<Self> {
        let model = project.parts.get::<ModelBank>()?.open(doc)?;
        model.index(ObjectKind::Mesh, mesh).ok_or_else(gone)?;
        let description = of_objects(project, "MODEL_Vanilla_History_Revert_Geometry", model, &[mesh]);
        Ok(Self { doc, mesh, geometry, description })
    }

    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let model = project.parts.get_mut::<ModelBank>()?.open_mut(self.doc)?;
        let index = model.index(ObjectKind::Mesh, self.mesh).ok_or_else(gone)?;
        let mesh = model.flver_mut().meshes.get_mut(index);
        self.geometry.swap(mesh.ok_or_else(|| AppError::internal("A mesh has no place"))?);
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::These(vec![self.mesh]), reveal: None })
    }
}

impl Action for ReplaceGeometry {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.swap(project)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
