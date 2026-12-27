//! What a viewport shows of the project

use std::collections::HashMap;
use std::sync::Arc;

use sb_assets::flver::flver2::Flver2;
use sb_contract::{DocId, Project, ProjectType, Result};
use sb_io::{Matrix4x4, Quaternion};
use sb_project::locators::models::{map_collision, object_collision};
use sb_project::locators::ResourceDescriptor;
use sb_project::project_model::ProjectModel;
use sb_settings::HavokCollisionType;

use crate::model_core::flver0::Flver0Origin;
use crate::model_core::{ModelBank, ModelContainer, ModelDoc, ModelViews, ObjectKind};
use crate::model_edits::movable;

/// The model of a view, as it is now
pub(super) struct Picture {
    pub model: DocId,
    pub game: ProjectType,
    pub name: String,
    pub container: ModelContainer,
    pub flver: Arc<Flver2>,
    pub origin: Option<Arc<Flver0Origin>>,
    /// Turns the model in the viewport only
    pub display: Quaternion,
    pub nodes: Vec<u32>,
    pub dummies: Vec<u32>,
    pub meshes: Vec<u32>,
    pub collision: Option<Collision>,
    /// All that can be clicked, and whether it is seen
    pub objects: HashMap<u32, Object>,
    /// The part of the selection that the handles move
    pub movable: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Object {
    pub kind: ObjectKind,
    pub index: usize,
    pub is_hidden: bool,
    pub is_selected: bool,
}

/// That of an object or asset, or for a map's EDGE file in Sekiro the one that its points lie on
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Collision {
    pub object: u32,
    pub resource: ResourceDescriptor,
    /// To the space of the model
    pub place: Matrix4x4,
}

/// What a view has to show
pub(super) enum Now {
    Nothing,
    /// The files of its next model are being read
    Loading {
        /// It is the one that is shown, which is read again
        keeps_model: bool,
    },
    Model(Box<Picture>),
}

impl Now {
    pub fn read(project: &Project, view: u32) -> Result<Self> {
        let shown = project.parts.get::<ModelViews>()?.get(view)?;
        let Some(model) = shown.model().filter(|_| shown.loading().is_none()) else {
            return Ok(match shown.loading() {
                Some(_) => Self::Loading { keeps_model: shown.model().is_some() },
                None => Self::Nothing,
            });
        };
        let bank = project.parts.get::<ModelBank>()?;
        let doc = bank.open(model)?;
        let game = project.parts.get::<ProjectModel>()?;
        let container = bank.container(doc.container)?.clone();

        let object = |kind| {
            let object = move |(index, id): (usize, &u32)| {
                let (is_hidden, is_selected) = (shown.is_hidden(*id), shown.is_selected(*id));
                (*id, Object { kind, index, is_hidden, is_selected })
            };
            doc.objects(kind).iter().enumerate().map(object)
        };
        let kinds = [ObjectKind::Node, ObjectKind::Dummy, ObjectKind::Mesh, ObjectKind::Collision, ObjectKind::Edge];
        Ok(Self::Model(Box::new(Picture {
            model,
            game: game.descriptor.project_type,
            name: doc.name.clone(),
            flver: doc.flver().clone(),
            origin: doc.origin().cloned(),
            display: doc.display_rotation,
            nodes: doc.objects(ObjectKind::Node).to_vec(),
            dummies: doc.objects(ObjectKind::Dummy).to_vec(),
            meshes: doc.objects(ObjectKind::Mesh).to_vec(),
            collision: collision(game, doc, &container),
            objects: kinds.into_iter().flat_map(object).collect(),
            movable: movable(doc, shown.selection()),
            container,
        })))
    }
}

fn collision(project: &ProjectModel, doc: &ModelDoc, container: &ModelContainer) -> Option<Collision> {
    if let (Some(collision), [object]) = (doc.collision(), doc.objects(ObjectKind::Collision)) {
        let binder = collision.binder.as_deref();
        let resource = object_collision(project, &container.name, &collision.name, binder);
        return Some(Collision { object: *object, resource, place: Matrix4x4::IDENTITY });
    }
    // The grapple points and ledges are on this, not on the map piece
    let (map, [object]) = (container.map.as_ref()?, doc.objects(ObjectKind::Edge)) else { return None };
    let resource = doc.is_edge_of_map().then(|| map_collision(project, map, &doc.name, HavokCollisionType::High))??;
    Some(Collision { object: *object, resource, place: doc.edge_space() })
}
