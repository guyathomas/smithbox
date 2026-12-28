//! Sekiro collision markings and EDGE files, addressed by the MSB collision model name.
//! WALL and NOJUMPWALL share one history step so a collision rebuild can move both sets of keys.
mod archive;
mod marks;

pub use marks::{triangle, Marks};

use super::{store::Slot, writing::Original};
use crate::session::{FileKind, MapSession};
use indexmap::IndexMap;
use sb_containers::{read_file_with, Bnd4Reader};
use sb_contract::{AppError, Changes, Description, DocId, Project, ProjectType, Result, TaskContext};
use sb_mapfiles::{Edge, NoJumpWall, Wall};
use sb_maps::read::read_options;
use sb_project::project_model::{FileKind as SourceKind, ProjectModel};
use sb_settings::Settings;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

pub(super) struct Bank(pub FileKind);

#[derive(Clone, PartialEq)]
enum Content {
    Wall(Arc<Wall>),
    NoJump(Arc<NoJumpWall>),
    Edge(Arc<Edge>),
}

#[derive(Default, Clone)]
struct Archive {
    loaded: bool,
    files: IndexMap<String, Content>,
    originals: HashMap<String, Arc<Original>>,
    /// Members added to an existing binder do not have an original stream.
    additions: Arc<parking_lot::Mutex<HashMap<String, super::SavedBytes>>>,
    damaged: HashSet<String>,
    prefix: String,
}

fn number(model: &str) -> Result<&str> {
    let id = model.get(1..).filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()));
    id.filter(|_| model.starts_with(['h', 'H', 'l', 'L']))
        .ok_or_else(|| AppError::invalid("Expected a collision model name"))
}

fn edge_name(project: &Project, map: DocId, model: &str) -> Result<String> {
    let map = project.parts.get::<MapSession>()?.map(map)?.name();
    Ok(format!("{map}_{}.edge.dcx", number(model)?).to_ascii_lowercase())
}

fn names(model: &str) -> Result<[String; 2]> {
    let id = number(model)?;
    Ok([format!("h{id}.wall.dcx"), format!("h{id}.nojumpwall.dcx")])
}

fn get(project: &Project, map: DocId, kind: FileKind, name: &str) -> Result<Option<Content>> {
    let Some((_, slot)) = Slot::<Archive>::find(project, map, kind)? else { return Ok(None) };
    if slot.current.damaged.contains(name) {
        return Err(damaged(name));
    }
    Ok(slot.current.files.get(name).cloned())
}

fn damaged(name: &str) -> AppError {
    AppError::conflict(format!("Cannot edit duplicate or damaged file {name}"))
}

/// The map's collision EDGE. An object has a separate, read-only EDGE in its OBJ BND.
pub fn edge(project: &Project, map: DocId, model: &str) -> Result<Option<Arc<Edge>>> {
    Ok(match get(project, map, FileKind::Edge, &edge_name(project, map, model)?)? {
        Some(Content::Edge(edge)) => Some(edge),
        _ => None,
    })
}

/// Whether a collision EDGE differs from what was loaded, independently of the last save.
pub fn edge_modified(project: &Project, map: DocId, model: &str) -> Result<bool> {
    let name = edge_name(project, map, model)?;
    Ok(Slot::<Archive>::find(project, map, FileKind::Edge)?
        .is_some_and(|(_, slot)| slot.current.files.get(&name) != slot.first.files.get(&name)))
}

/// Reads one object's embedded EDGE without taking the map lock for I/O.
pub fn object_edge(cx: &TaskContext, model: &str) -> Result<Option<Arc<Edge>>> {
    let Some((files, path)) = cx.read(|p| {
        let source = p.parts.get::<ProjectModel>()?;
        if source.descriptor.project_type != ProjectType::SDT {
            return Ok(None);
        }
        Ok(source
            .locator
            .list(SourceKind::Assets)
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case(model))
            .map(|e| (source.files.clone(), e.path.clone())))
    })?
    else {
        return Ok(None);
    };
    let options = read_options(ProjectType::SDT, &cx.shared().get::<Settings>());
    let binder = Bnd4Reader::new(files.fs().read(&path)?.to_vec(), &options)?;
    let Some(file) =
        binder.files.iter().find(|f| f.name.as_deref().is_some_and(|s| s.to_ascii_lowercase().ends_with(".edge")))
    else {
        return Ok(None);
    };
    Ok(Some(Arc::new(read_file_with::<Edge>(&binder.read_file(file)?, &options)?.0)))
}

pub fn wall(project: &Project, map: DocId, model: &str) -> Result<Option<Arc<Wall>>> {
    Ok(match get(project, map, FileKind::Wall, &names(model)?[0])? {
        Some(Content::Wall(wall)) => Some(wall),
        _ => None,
    })
}

pub fn no_jump(project: &Project, map: DocId, model: &str) -> Result<Option<Arc<NoJumpWall>>> {
    Ok(match get(project, map, FileKind::Wall, &names(model)?[1])? {
        Some(Content::NoJump(no_jump)) => Some(no_jump),
        _ => None,
    })
}

/// Replace or delete the EDGE of a collision.
pub fn replace_edge(
    project: &mut Project,
    map: DocId,
    model: &str,
    edge: Option<Edge>,
    description: Description,
) -> Result<Option<Changes>> {
    let change = (edge_name(project, map, model)?, edge.map(|v| Content::Edge(Arc::new(v))));
    replace(project, map, FileKind::Edge, [change], description)
}

fn replace(
    project: &mut Project,
    map: DocId,
    kind: FileKind,
    changes: impl IntoIterator<Item = (String, Option<Content>)>,
    description: Description,
) -> Result<Option<Changes>> {
    let source = project.parts.get::<ProjectModel>()?;
    if source.descriptor.project_type != ProjectType::SDT {
        return Err(AppError::refused("Sekiro collision files are not available in this game"));
    }
    let known = Slot::<Archive>::find(project, map, kind)?;
    let mut next = known.map(|(_, s)| s.current.as_ref().clone()).unwrap_or_default();
    let mut changed = false;
    for (name, content) in changes {
        if next.damaged.contains(&name) {
            return Err(damaged(&name));
        }
        if next.files.get(&name) == content.as_ref() {
            continue;
        }
        if let Some(value) = content {
            next.files.insert(name, value);
        } else {
            next.files.shift_remove(&name);
        }
        changed = true;
    }
    if !changed {
        return Ok(None);
    }
    let doc = if let Some((doc, _)) = known {
        doc
    } else {
        let paths = archive::paths(kind, project.parts.get::<MapSession>()?.map(map)?.name())?;
        if !super::store::can_create(project, map, kind, "") {
            return Err(AppError::conflict(format!("Could not read existing binder {}", paths[0])));
        }
        Slot::open(project, map, kind, paths[0].clone(), Archive::default())?
    };
    Slot::replace(project, map, doc, next, description).map(Some)
}
