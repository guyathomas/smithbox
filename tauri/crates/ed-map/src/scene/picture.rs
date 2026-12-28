//! What a viewport has to know of the project, read in one go

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_contract::{DocId, Project, ProjectType, Result};
use sb_havok::HavokDocument;
use sb_io::Matrix4x4;
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use sb_viewport::{without_children, Transform};

use super::drawn::{file_stem, read_drawn, Drawn, FindPrefab};
use super::dress::{DressFiles, Wanted};
use super::light::{LitPlaces, SceneLight};
use crate::entities::{self, Places};
use crate::havok_banks::{HavokFile, HavokFiles};
use crate::page;
use crate::session::{FileKind, MapLoads, MapSession, MapViews, OpenMap};

/// The maps of a view, as they are now
#[derive(Default)]
pub(super) struct Picture {
    pub maps: Vec<MapPicture>,
    pub selected: HashSet<u32>,
    pub hidden: HashSet<u32>,
    /// The part of the selection that the handles move, with where the handles are for each
    pub movable: Vec<(u32, Transform)>,
    /// Maps are being loaded, and until then the user can't edit
    pub is_loading: bool,
    /// What the objects should show beside themselves
    pub wanted: Wanted,
    pub light: SceneLight,
    settings: Option<Arc<Settings>>,
}

pub(super) struct MapPicture {
    pub map: DocId,
    pub name: String,
    pub objects: Vec<(u32, Drawn)>,
    pub collision: Vec<CollisionFile>,
    pub lit: LitPlaces,
    changes: u64,
}

/// A collision file that the editor holds
#[derive(Clone)]
pub(super) struct CollisionFile {
    pub stem: String,
    pub document: Option<Arc<HavokDocument>>,
    /// It isn't as it is on the disk
    pub is_edited: bool,
}

impl PartialEq for CollisionFile {
    fn eq(&self, other: &Self) -> bool {
        let pointer = |file: &Self| file.document.as_ref().map(Arc::as_ptr);
        (&self.stem, self.is_edited, pointer(self)) == (&other.stem, other.is_edited, pointer(other))
    }
}

impl Picture {
    /// Only what has changed is read again of `before`
    pub fn read(
        project: &Project,
        view: u32,
        before: &mut Self,
        prefab: FindPrefab,
        dressing: &DressFiles,
    ) -> Result<Self> {
        let session = project.parts.get::<MapSession>()?;
        let shown = project.parts.get::<MapViews>()?.get(view)?;
        let settings = project.shared.get::<Settings>();
        let is_same = before.settings.as_ref().is_some_and(|before| Arc::ptr_eq(before, &settings));
        // Their objects are rows of params, whose changes the map doesn't count
        let has_rows = matches!(
            project.parts.get::<ProjectModel>()?.descriptor.project_type,
            ProjectType::DS2 | ProjectType::DS2S
        );
        let mut maps = Vec::new();
        for map in session.maps().iter().filter(|map| map.view() == view) {
            let old = before.maps.iter().position(|old| old.map == map.id()).map(|at| before.maps.swap_remove(at));
            let collision = collision(project, map)?;
            let is_current =
                |old: &MapPicture| is_same && !has_rows && old.changes == map.changes() && old.collision == collision;
            maps.push(match old {
                Some(old) if is_current(&old) => old,
                old => MapPicture {
                    map: map.id(),
                    name: map.name().to_owned(),
                    objects: read_drawn(project, map, prefab)?,
                    collision,
                    lit: LitPlaces::read(project, map, old.as_ref().map(|old| &old.lit))?,
                    changes: map.changes(),
                },
            });
        }
        let wanted = Wanted::read(project, &maps, &settings, dressing)?;
        let progress = project.parts.get::<MapLoads>()?.progress(&project.shared, view);
        Ok(Self {
            maps,
            selected: shown.objects().iter().copied().collect(),
            hidden: page::hidden_objects(project).clone(),
            movable: movable(project, shown.objects())?,
            is_loading: progress.total > progress.done,
            wanted,
            light: SceneLight::read(project, view, &settings.viewport, &dressing.gparams)?,
            settings: Some(settings),
        })
    }

    pub fn objects(&self) -> impl Iterator<Item = &(u32, Drawn)> + Clone {
        self.maps.iter().flat_map(|map| &map.objects)
    }
}

fn collision(project: &Project, map: &OpenMap) -> Result<Vec<CollisionFile>> {
    let files = project.parts.get::<HavokFiles>()?.of(map.id(), FileKind::Collision);
    let file = |file: &HavokFile| CollisionFile {
        stem: file_stem(file.name()),
        document: file.document().cloned(),
        is_edited: file.is_added_or_changed(),
    };
    Ok(files.map(file).collect())
}

/// The selected objects that have a place, without those that already follow another one
fn movable(project: &Project, selected: &[u32]) -> Result<Vec<(u32, Transform)>> {
    let session = project.parts.get::<MapSession>()?;
    let is_placed = |id: &u32| session.entity(*id).is_ok_and(|entity| entity.kind().has_transform());
    let placed: Vec<u32> = selected.iter().copied().filter(is_placed).collect();
    let parent = |id: u32| session.entity(id).ok()?.parent();
    let place = |id: u32| {
        let place = Places::of(project, session.map_of(id)?).root_local_transform(id)?;
        Ok((id, transform_of(&place)))
    };
    without_children(&placed, parent).into_iter().map(place).collect()
}

/// Where everything is that moves when the handles are dragged from one place to another
pub(super) fn dragged(
    project: &Project,
    objects: &[(u32, Transform)],
    from: &Transform,
    to: &Transform,
) -> Result<HashMap<u32, Matrix4x4>> {
    let session = project.parts.get::<MapSession>()?;
    let mut moved = HashMap::new();
    for (id, _) in objects {
        let map = session.map_of(*id)?;
        let places = Places::of(project, map);
        let local = places.project_gizmo_delta(*id, &place_of(from), &place_of(to))?;
        let world = local.matrix() * places.parent_world(*id)?;
        moved.insert(*id, world);
        // What it holds goes with it
        let below = map.below(*id).into_iter().filter(|child| child != id);
        if let Some(back) = places.world_matrix(*id)?.invert() {
            for child in below {
                moved.insert(child, places.world_matrix(child)? * back * world);
            }
        }
    }
    Ok(moved)
}

pub(super) fn transform_of(place: &entities::Transform) -> Transform {
    Transform::new(place.position, place.rotation, place.scale)
}

pub(super) fn place_of(transform: &Transform) -> entities::Transform {
    entities::Transform { position: transform.position, rotation: transform.rotation, scale: transform.scale }
}
