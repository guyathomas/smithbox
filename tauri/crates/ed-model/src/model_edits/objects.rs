//! Actions that add, remove and move the materials, bones, dummies and meshes of a model.

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result, Reveal};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::describe::{name_dummy, name_mesh, of_objects};
use super::fields::{gone, mark_owners};
use super::remapper::{
    blocking_references, describe_references, link_cloned_nodes, link_new_nodes, remap, unlink_nodes, IndexChanges,
    ListOrder, ModelEntries,
};
use crate::model_core::{text, ModelBank, ModelDoc, ModelObject, ModelViews, ObjectKind, EDITOR};

/// Puts a new material, bone, dummy or mesh at the end of its list (`AddModelObjectAction.cs`), where it moves none that
/// others refer to by index. A bone gets its links, and the bones of a dummy are marked.
pub struct AddObject {
    doc: DocId,
    id: Option<u32>,
    /// While it isn't in the model.
    object: Option<ModelObject>,
    links: IndexChanges,
    description: Description,
}

/// Puts copies of objects at the end of their lists, and selects them (`CloneModelObjectAction.cs`).
pub struct DuplicateObjects {
    doc: DocId,
    originals: Vec<u32>,
    copies: Vec<u32>,
    /// The copies while they aren't in the model.
    removed: Vec<ModelObject>,
    links: IndexChanges,
    description: Description,
}

/// Takes objects out of a model, and rewrites the indices that refer to those behind them (`DeleteModelObjectAction.cs`).
pub struct DeleteObjects {
    doc: DocId,
    objects: Vec<u32>,
    /// With their indices, the highest first.
    removed: Vec<(u32, usize, ModelObject)>,
    unlinked: IndexChanges,
    remapped: IndexChanges,
    description: Description,
}

/// Moves an object within its list, and what refers to it by index (`OrderModelObjectAction.cs`).
pub struct ReorderObject {
    doc: DocId,
    object: u32,
    to: Move,
    /// Where it was.
    from: usize,
    remapped: IndexChanges,
    description: Description,
}

/// `TreeObjectOrderMovementType`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ModelObjectMove")]
pub enum Move {
    Up,
    Down,
    Top,
    Bottom,
}

/// Selects objects in the view that shows the model.
fn reveal(project: &Project, doc: DocId, objects: &[u32]) -> Option<Reveal> {
    let view = project.parts.get::<ModelViews>().ok()?.showing(doc)?;
    Some(Reveal { editor: EDITOR, view, objects: objects.to_vec() })
}

fn model(project: &mut Project, doc: DocId) -> Result<&mut ModelDoc> {
    project.parts.get_mut::<ModelBank>()?.open_mut(doc)
}

/// Those that can be added, removed and moved: not the files beside the model, nor its skeletons.
pub(super) fn listed(model: &ModelDoc, objects: &[u32]) -> Vec<u32> {
    let mut listed = Vec::with_capacity(objects.len());
    for object in objects {
        if model.place(*object).is_some_and(|(kind, _)| kind.is_listed()) && !listed.contains(object) {
            listed.push(*object);
        }
    }
    listed
}

impl AddObject {
    pub fn new(project: &Project, doc: DocId, object: ModelObject) -> Result<Self> {
        if !object.kind().is_listed() {
            return Err(AppError::invalid(format!("{:?} can't be added", object.kind())));
        }
        let model = project.parts.get::<ModelBank>()?.open(doc)?;
        let words = project.shared.get::<Localization>();
        let name = match &object {
            ModelObject::Material(material) => material.name.clone(),
            ModelObject::Node(node) => node.name.clone(),
            ModelObject::Dummy(dummy) => name_dummy(&words, dummy.reference_id),
            ModelObject::Mesh(_) => name_mesh(&words, model.objects(ObjectKind::Mesh).len()),
            _ => String::new(),
        };
        let name = if name.is_empty() { words.get("MODEL_History_Unnamed").to_owned() } else { name };
        let description = Description::new(words.format("MODEL_History_Add", &[&name]));
        Ok(Self { doc, id: None, object: Some(object), links: IndexChanges::default(), description })
    }

    #[must_use]
    pub fn named(self, name: String) -> Self {
        Self { description: Description::new(name), ..self }
    }
}

impl Action for AddObject {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        let id = match self.id {
            Some(id) => id,
            None => ModelBank::new_objects(project, self.doc, 1)?.start,
        };
        self.id = Some(id);
        let model = model(project, self.doc)?;
        let object = self.object.take().ok_or_else(|| AppError::internal("The object is in the model already"))?;
        let index = model.objects(object.kind()).len();
        let bones = match &object {
            ModelObject::Dummy(dummy) => vec![dummy.parent_bone_index, dummy.attach_bone_index],
            _ => Vec::new(),
        };
        let is_node = object.kind() == ObjectKind::Node;
        model.insert(index, id, object)?;
        self.links = match is_node {
            true => link_new_nodes(model.flver_mut(), &[index]),
            false => mark_owners(model, &bones),
        };
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::All, reveal: reveal(project, self.doc, &[id]) })
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let id = self.id.ok_or_else(gone)?;
        let model = model(project, self.doc)?;
        self.links.swap(model.flver_mut());
        self.object = Some(model.remove(id)?.1);
        ModelViews::deselect(project, &[id]);
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::All, reveal: reveal(project, self.doc, &[]) })
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

impl DuplicateObjects {
    /// `None` when none of the objects can be copied.
    pub fn new(project: &Project, doc: DocId, objects: &[u32]) -> Result<Option<Self>> {
        let model = project.parts.get::<ModelBank>()?.open(doc)?;
        let originals = listed(model, objects);
        if originals.is_empty() {
            return Ok(None);
        }
        let description = of_objects(project, "MODEL_History_Duplicate", model, &originals);
        let (copies, removed, links) = (Vec::new(), Vec::new(), IndexChanges::default());
        Ok(Some(Self { doc, originals, copies, removed, links, description }))
    }
}

fn copy(model: &ModelDoc, object: u32) -> Option<ModelObject> {
    let (kind, index) = model.place(object)?;
    let flver = model.flver();
    Some(match kind {
        ObjectKind::Material => ModelObject::Material(flver.materials.get(index)?.clone()),
        ObjectKind::Node => ModelObject::Node(flver.nodes.get(index)?.clone()),
        ObjectKind::Dummy => ModelObject::Dummy(flver.dummies.get(index)?.clone()),
        ObjectKind::Mesh => ModelObject::Mesh(Box::new(flver.meshes.get(index)?.clone())),
        _ => return None,
    })
}

impl Action for DuplicateObjects {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        if !redo {
            let bank = project.parts.get::<ModelBank>()?;
            let model = bank.open(self.doc)?;
            let copies: Option<Vec<_>> = self.originals.iter().map(|object| copy(model, *object)).collect();
            self.removed = copies.ok_or_else(gone)?;
            self.copies = ModelBank::new_objects(project, self.doc, self.originals.len())?.collect();
        }
        let model = model(project, self.doc)?;
        let mut nodes = Vec::new();
        for ((object, id), original) in self.removed.drain(..).zip(&self.copies).zip(&self.originals) {
            let kind = object.kind();
            let index = model.objects(kind).len();
            model.insert(index, *id, object)?;
            match kind {
                ObjectKind::Mesh => model.set_mesh_source(*id, model.mesh_source(*original)),
                ObjectKind::Node => nodes.extend(model.index(kind, *original).map(|original| (original, index))),
                _ => {}
            }
        }
        self.links = link_cloned_nodes(model.flver_mut(), &nodes);
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::All, reveal: reveal(project, self.doc, &self.copies) })
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let model = model(project, self.doc)?;
        self.links.swap(model.flver_mut());
        for id in self.copies.iter().rev() {
            self.removed.push(model.remove(*id)?.1);
        }
        self.removed.reverse();
        ModelViews::deselect(project, &self.copies);
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::All, reveal: reveal(project, self.doc, &self.originals) })
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Where objects are in the lists that others refer to.
fn entries(model: &ModelDoc, objects: &[u32]) -> ModelEntries {
    let mut entries = ModelEntries::default();
    for (kind, index) in objects.iter().filter_map(|object| model.place(*object)) {
        match kind {
            ObjectKind::Material => entries.materials.insert(index),
            ObjectKind::Node => entries.nodes.insert(index),
            ObjectKind::Dummy => entries.dummies.insert(index),
            ObjectKind::Mesh => entries.meshes.insert(index),
            _ => false,
        };
    }
    entries
}

impl DeleteObjects {
    /// `None` when none of the objects can be deleted. `Refused` when something that stays refers to one of them.
    pub fn new(project: &Project, doc: DocId, objects: &[u32]) -> Result<Option<Self>> {
        let model = project.parts.get::<ModelBank>()?.open(doc)?;
        let objects = listed(model, objects);
        if objects.is_empty() {
            return Ok(None);
        }
        let references = blocking_references(model.flver(), &entries(model, &objects));
        if !references.is_empty() {
            let references = describe_references(&references);
            return Err(AppError::refused(text(project, "MODEL_Action_Delete_Blocked", &[&references])));
        }
        let description = of_objects(project, "MODEL_History_Delete", model, &objects);
        let (unlinked, remapped) = (IndexChanges::default(), IndexChanges::default());
        Ok(Some(Self { doc, objects, removed: Vec::new(), unlinked, remapped, description }))
    }
}

impl Action for DeleteObjects {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        let model = model(project, self.doc)?;
        let entries = entries(model, &self.objects);
        let (materials, nodes) = (model.flver().materials.len(), model.flver().nodes.len());
        let left = |len: usize, gone: &std::collections::BTreeSet<usize>| {
            ListOrder::new(len, (0..len).filter(|index| !gone.contains(index)).map(Some))
        };
        let (materials, nodes) = (left(materials, &entries.materials), left(nodes, &entries.nodes));

        // While the links still have the old indices
        let gone_nodes: Vec<_> =
            self.objects.iter().filter_map(|object| model.index(ObjectKind::Node, *object)).collect();
        self.unlinked = unlink_nodes(model.flver_mut(), &gone_nodes);
        let mut places: Vec<_> =
            self.objects.iter().filter_map(|object| Some((*object, model.place(*object)?.1))).collect();
        places.sort_by_key(|(_, index)| std::cmp::Reverse(*index));
        for (object, index) in places {
            self.removed.push((object, index, model.remove(object)?.1));
        }
        self.remapped = remap(model.flver_mut(), &materials, &nodes);
        ModelViews::deselect(project, &self.objects);
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::All, reveal: reveal(project, self.doc, &[]) })
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let model = model(project, self.doc)?;
        self.remapped.swap(model.flver_mut());
        for (id, index, object) in self.removed.drain(..).rev() {
            model.insert(index, id, object)?;
        }
        self.unlinked.swap(model.flver_mut());
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::All, reveal: reveal(project, self.doc, &self.objects) })
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

impl ReorderObject {
    /// `None` when it is there already.
    pub fn new(project: &Project, doc: DocId, object: u32, to: Move) -> Result<Option<Self>> {
        let model = project.parts.get::<ModelBank>()?.open(doc)?;
        let (from, new) = way(model, object, to)?;
        let description = of_objects(project, "MODEL_History_Reorder", model, &[object]);
        Ok((new != from).then(|| Self { doc, object, to, from, remapped: IndexChanges::default(), description }))
    }
}

/// The index of an object, and the one it moves to.
fn way(model: &ModelDoc, object: u32, to: Move) -> Result<(usize, usize)> {
    let (kind, from) = model.place(object).filter(|(kind, _)| kind.is_listed()).ok_or_else(gone)?;
    let last = model.objects(kind).len() - 1;
    let new = match to {
        Move::Up => from.saturating_sub(1),
        Move::Down => last.min(from + 1),
        Move::Top => 0,
        Move::Bottom => last,
    };
    Ok((from, new))
}

impl Action for ReorderObject {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        let model = model(project, self.doc)?;
        // As the list is now: what was done before it in the same step can have moved the object
        let (from, to) = way(model, self.object, self.to)?;
        model.reorder(self.object, to)?;
        self.from = from;
        let order = |len: usize| {
            let mut order: Vec<_> = (0..len).map(Some).collect();
            let moved = order.remove(from);
            order.insert(to, moved);
            ListOrder::new(len, order)
        };
        let (materials, nodes) = match model.place(self.object) {
            Some((kind @ ObjectKind::Material, _)) => (order(model.objects(kind).len()), ListOrder::default()),
            Some((kind @ ObjectKind::Node, _)) => (ListOrder::default(), order(model.objects(kind).len())),
            _ => <_>::default(),
        };
        self.remapped = remap(model.flver_mut(), &materials, &nodes);
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::All, reveal: None })
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let model = model(project, self.doc)?;
        self.remapped.swap(model.flver_mut());
        model.reorder(self.object, self.from)?;
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::All, reveal: None })
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
