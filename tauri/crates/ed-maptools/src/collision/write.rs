//! Shape building happens off the project thread. Compare the placements and source
//! documents once more before applying all changes as one step. Only the affected
//! collision binders and their Sekiro walls are saved, never an unrelated map edit.
use super::data::{stale, File, Stamp, Work};
use ed_map::{
    companion::sekiro::Marks,
    havok_banks::{describe_collision, replace_files, HavokFiles, Layer, NewContent},
    session::{history, FileKind, MapBank, MapSession},
};
use sb_collision::{
    mesh::CollisionBody,
    shapes::{self, Mesh},
};
use sb_contract::{AppError, Changes, Description, DocId, Project, ProjectType, Result, TaskContext};
use sb_edit::{edit_and_save, Edit, PendingFile};
use sb_havok::HavokDocument;
use sb_hkgeom::{builders::hkp, collision::bodies};
use std::{cell::RefCell, collections::HashMap, sync::Arc};

pub struct Replacement {
    pub map: DocId,
    pub model: String,
    pub name: String,
    pub original: Option<Arc<HavokDocument>>,
    pub document: HavokDocument,
    /// New shape key of a retained triangle. A key not present here has gone away.
    pub keys: HashMap<u32, u32>,
}

impl Replacement {
    pub fn new(file: &File) -> Self {
        Self {
            map: file.map,
            model: file.model.clone(),
            name: file.name.clone(),
            original: Some(file.source.clone()),
            document: file.source.as_ref().clone(),
            keys: HashMap::new(),
        }
    }

    pub fn rebuild(&mut self, body: &CollisionBody, mesh: Mesh, keys: &[u32], preserve_hkp: bool) -> Result<()> {
        if mesh.triangles.is_empty() {
            return Err(AppError::refused(format!("No triangles left in {}", self.name)));
        }
        if keys.len() > mesh.triangles.len()
            || mesh.materials.len() != mesh.triangles.len()
            || mesh.vertices.iter().any(|v| !super::finite(*v))
        {
            return Err(AppError::invalid(format!("Invalid collision mesh for {}", self.name)));
        }
        let graph = &mut self.document.objects;
        let shape = bodies(graph)?.into_iter().find(|b| b.at == body.body()).and_then(|b| b.shape).ok_or_else(stale)?;
        let built = if preserve_hkp && hkp::is_supported(graph, shape) {
            if keys.len() != mesh.triangles.len() {
                return Err(stale());
            }
            shapes::move_hkp_vertices(graph, shape, mesh.vertices, mesh.triangles, keys)?
        } else {
            shapes::build_mesh(graph, shape, mesh)?
        }
        .ok_or_else(|| AppError::refused(format!("Could not build collision in {}", self.name)))?;
        if built.keys.len() != mesh.triangles.len()
            || built.keys.iter().all(Option::is_none)
            || !shapes::set_shape(graph, body.body(), built.shape)?
        {
            return Err(AppError::refused(format!("Could not replace the collision shape in {}", self.name)));
        }
        // Subtraction can leave several triangles with the same old key. As
        // in the editor, its mark stays on the first fragment.
        for (&old, key) in keys.iter().zip(built.keys) {
            if let Some(new) = key {
                self.keys.entry(old).or_insert(new);
            }
        }
        Ok(())
    }

    fn verify(&self, project: &Project) -> Result<()> {
        let current = project.parts.get::<HavokFiles>()?.find(self.map, FileKind::Collision, &self.name);
        match (current, &self.original) {
            (None, None) => Ok(()),
            (Some(file), Some(old)) if file.document().is_some_and(|d| Arc::ptr_eq(d, old)) => Ok(()),
            _ => Err(stale()),
        }
    }

    fn run(self, project: &mut Project, game: ProjectType, description: Description) -> Result<()> {
        self.verify(project)?;
        if game == ProjectType::SDT && Layer::of(&self.name) == Some(Layer::Low) && self.original.is_some() {
            let current = Marks::get(project, self.map, &self.model)?;
            let remapped = current.remap(&self.keys);
            if current != remapped {
                remapped.replace(project, self.map, &self.model, description.clone())?;
            }
        }
        let file = NewContent { name: self.name, document: Some(Arc::new(self.document)) };
        replace_files(project, self.map, FileKind::Collision, vec![file], description)?
            .ok_or_else(stale)?
            .run(project)?;
        Ok(())
    }
}

pub fn edited(cx: &TaskContext, work: &Work) -> Result<Vec<Replacement>> {
    let mut changes = Vec::new();
    for file in work.files.iter().filter(|f| f.dirty()) {
        cx.check()?;
        let mut change = Replacement::new(file);
        for body in file.bodies.iter().filter(|b| b.is_edited()) {
            let input = body.build_input();
            change.rebuild(body, input.mesh(), &input.keys, body.repainted_count() == 0)?;
        }
        changes.push(change);
    }
    Ok(changes)
}

pub fn apply(
    project: &mut Project,
    stamp: &Stamp,
    changes: Vec<Replacement>,
    description: Option<Description>,
    other: impl FnOnce(&mut Project) -> Result<()>,
) -> Result<Changes> {
    stamp.verify(project)?;
    if changes.is_empty() {
        return Err(AppError::refused("There are no collision changes to commit"));
    }
    let name = description.unwrap_or_else(|| describe_collision(project));
    let (_, changes) = project.group(history(stamp.view), name.clone(), |project| {
        for change in changes {
            if !stamp.maps.iter().any(|m| m.id == change.map) {
                return Err(stale());
            }
            change.run(project, stamp.game, name.clone())?;
        }
        other(project)
    })?;
    Ok(changes)
}

/// The project may change between the edit and the preparation of its save, or
/// during a write. Never start a write with someone else's newer collision.
pub fn save(cx: &TaskContext, run: impl FnOnce(&mut Project) -> Result<Changes>) -> Result<Vec<String>> {
    cx.check()?;
    let due = RefCell::new(HashMap::new());
    let report = edit_and_save(
        &cx.uncancellable(),
        |project| {
            let changed = run(project)?;
            let mut due = due.borrow_mut();
            for map in project.parts.get::<MapSession>()?.maps() {
                for file in map.files() {
                    if matches!(file.kind, FileKind::Collision | FileKind::Wall) && changed.docs.contains(&file.doc) {
                        due.insert(file.doc, project.documents().version(file.doc));
                    }
                }
            }
            Ok(())
        },
        |project| pending(project, &due.borrow()),
    )?;
    if let Some(failure) = report.failed.first() {
        return Err(failure.error.clone());
    }
    Ok(report.saved)
}

fn pending(project: &Project, due: &HashMap<DocId, Option<u32>>) -> Result<Vec<PendingFile>> {
    for (&id, &version) in due {
        if version.is_none() || project.documents().version(id) != version {
            return Err(stale());
        }
    }
    let mut files = vec![];
    let mut banks = project.shared.services::<dyn MapBank>();
    banks.sort_by_key(|bank| bank.kind());
    for map in project.parts.get::<MapSession>()?.maps() {
        for bank in &banks {
            let docs: Vec<_> = map
                .files()
                .iter()
                .filter(|f| f.kind == bank.kind() && due.contains_key(&f.doc))
                .map(|f| f.doc)
                .collect();
            if !docs.is_empty() {
                files.extend(bank.save(project, map, &docs)?);
            }
        }
    }
    Ok(files)
}
