use std::collections::HashSet;

use sb_assets::flver::flver2::Flver2;
use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, PropertyEdit, Result};
use sb_core::props::FieldChange;
use sb_fields::{FieldPath, Object, Step, Value};
use sb_settings::Localization;

use super::describe::{field_name, name_objects, of_fields};
use super::remapper::{can_be_under, mark_dummy_owners, move_to_chain, IndexChanges};
use crate::model_core::{text, ModelBank, ModelDoc, ObjectKind};

/// Sets fields of objects, or changes the lists in them (`ModelPropertyChangeAction.cs`, `ModelAddListEntryAction.cs`,
/// `ModelRemoveListEntryAction.cs`).
///
/// What goes with the parent of a bone or dummy follows it: the links between the bones, and what marks the bones of
/// dummies.
pub struct EditFields {
    doc: DocId,
    edits: Vec<FieldEdit>,
    /// What followed from them, in this order.
    followed: Vec<Followed>,
    description: Description,
}

/// A new value for a field of an object.
#[derive(Debug, Clone)]
pub struct FieldEdit {
    object: u32,
    change: Change,
}

#[derive(Debug, Clone)]
enum Change {
    Set(FieldPath, Value),
    /// Of the property grid.
    Grid(FieldChange),
}

enum Followed {
    Links(IndexChanges),
    Edit(FieldEdit),
}

/// A field that names the bone of an object, with its value from before the edit.
#[derive(Clone, Copy)]
struct BoneField {
    edit: usize,
    kind: BoneFieldKind,
    index: usize,
    old: i16,
}

#[derive(Clone, Copy, PartialEq)]
enum BoneFieldKind {
    NodeParent,
    DummyParent,
    DummyAttach,
}

impl FieldEdit {
    /// The value has the type of the field.
    pub fn set(object: u32, path: FieldPath, value: impl Into<Value>) -> Self {
        Self { object, change: Change::Set(path, value.into()) }
    }

    /// For a field of the object itself.
    pub fn set_field(object: u32, name: &str, value: impl Into<Value>) -> Self {
        Self::set(object, FieldPath::from(vec![Step::Field(name.to_owned())]), value)
    }

    fn path(&self) -> &FieldPath {
        match &self.change {
            Change::Set(path, _) => path,
            Change::Grid(change) => change.path(),
        }
    }

    /// Makes the change, or takes it back the next time.
    fn swap(&mut self, doc: &mut ModelDoc) -> Result<()> {
        let object = doc.object_mut(self.object).ok_or_else(gone)?;
        match &mut self.change {
            Change::Set(path, value) => *value = path.set(object, value.clone())?,
            Change::Grid(change) => change.swap(object)?,
        }
        Ok(())
    }
}

impl Followed {
    fn swap(&mut self, doc: &mut ModelDoc) -> Result<()> {
        match self {
            Self::Links(links) => links.swap(doc.flver_mut()),
            Self::Edit(edit) => edit.swap(doc)?,
        }
        Ok(())
    }
}

impl EditFields {
    /// `None` when every field has its new value already.
    pub fn new(project: &Project, doc: DocId, edits: Vec<FieldEdit>) -> Result<Option<Self>> {
        let model = project.parts.get::<ModelBank>()?.open(doc)?;
        let mut changed = Vec::with_capacity(edits.len());
        for edit in edits {
            let object = editable(model, edit.object)?;
            if !matches!(&edit.change, Change::Set(path, value) if path.get(object)? == *value) {
                changed.push(edit);
            }
        }
        if changed.is_empty() {
            return Ok(None);
        }
        let (mut fields, mut objects) = (Vec::new(), Vec::new());
        for edit in &changed {
            let field = model.object(edit.object).and_then(|object| field_name(object, edit.path()));
            if !fields.contains(&field) {
                fields.push(field);
            }
            if objects.last() != Some(&edit.object) && !objects.contains(&edit.object) {
                objects.push(edit.object);
            }
        }
        let description = of_fields(&project.shared.get::<Localization>(), model, &fields, &objects);
        Ok(Some(Self { doc, edits: changed, followed: Vec::new(), description }))
    }

    /// An edit of the property grid. `vanilla` gives the same object of the game's own model.
    pub fn of_grid<'a>(
        project: &'a Project,
        doc: DocId,
        objects: &[u32],
        edit: &PropertyEdit,
        vanilla: impl Fn(u32) -> Option<&'a dyn Object>,
    ) -> Result<Option<Self>> {
        let model = project.parts.get::<ModelBank>()?.open(doc)?;
        let words = project.shared.get::<Localization>();
        // An object that is given twice must not get two entries
        let mut seen = HashSet::new();
        let objects: Vec<_> = objects.iter().copied().filter(|object| seen.insert(*object)).collect();
        let mut edits = Vec::new();
        for &object in &objects {
            if let Some(change) = FieldChange::of(editable(model, object)?, edit, vanilla(object), &words)? {
                edits.push(FieldEdit { object, change: Change::Grid(change) });
            }
        }
        let key = match edit {
            PropertyEdit::Insert { .. } => "MODEL_History_Add_Entry",
            PropertyEdit::Remove { .. } => "MODEL_History_Remove_Entry",
            _ => return Self::new(project, doc, edits),
        };
        let Some(first) = edits.first() else { return Ok(None) };
        let list = match first.path().steps().last() {
            Some(Step::Field(name)) => name,
            _ => words.get("MODEL_History_Field_Unnamed"),
        };
        let description = Description::new(words.format(key, &[&list, &name_objects(&words, model, &objects)]));
        Ok(Some(Self { doc, edits, followed: Vec::new(), description }))
    }

    #[must_use]
    pub fn named(self, name: String) -> Self {
        Self { description: Description::new(name), ..self }
    }

    fn changes(&self) -> Changes {
        let has_links = self.followed.iter().any(|f| matches!(f, Followed::Links(links) if !links.is_empty()));
        let ids = match has_links {
            true => ChangedIds::All,
            false => ChangedIds::These(self.edits.iter().map(|edit| edit.object).collect()),
        };
        Changes { docs: vec![self.doc], ids, reveal: None }
    }
}

impl Action for EditFields {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let model = project.parts.get_mut::<ModelBank>()?.open_mut(self.doc)?;
        let bones = bone_fields(model, &self.edits);
        swap_all(model, &mut self.edits)?;
        if redo {
            self.followed.iter_mut().try_for_each(|followed| followed.swap(model))?;
            return Ok(self.changes());
        }

        let (mut parents, dummies): (Vec<_>, Vec<_>) =
            bones.into_iter().partition(|bone| bone.kind == BoneFieldKind::NodeParent);
        let mut refused = Vec::new();
        if !parents.is_empty() {
            let flver = model.flver_mut();
            refused = refuse_circles(flver, &mut parents);
            self.followed.extend(move_bones(flver, &parents).into_iter().map(Followed::Links));
        }
        for bone in dummies {
            let dummy = self.edits[bone.edit].object;
            let is_set = |edit: &FieldEdit| {
                let is_it = matches!(edit.path().steps(), [Step::Field(field)] if field == "FollowAttachBone");
                is_it && edit.object == dummy
            };
            self.followed.extend(follow(model, bone, self.edits.iter().any(is_set)));
        }
        // The other objects keep the edit
        let mut message = None;
        for (bone, parent) in refused.into_iter().rev() {
            self.edits.remove(bone.edit);
            let node = &project.parts.get::<ModelBank>()?.open(self.doc)?.flver().nodes[bone.index];
            let text = text(project, "MODEL_Properties_Parent_Refused", &[&node.name, &parent]);
            if !self.edits.is_empty() {
                tracing::error!("{text}");
            }
            message = Some(text);
        }
        match message {
            Some(message) if self.edits.is_empty() => Err(AppError::refused(message)),
            _ => Ok(self.changes()),
        }
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let model = project.parts.get_mut::<ModelBank>()?.open_mut(self.doc)?;
        self.followed.iter_mut().rev().try_for_each(|followed| followed.swap(model))?;
        self.edits.iter_mut().rev().try_for_each(|edit| edit.swap(model))?;
        Ok(self.changes())
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// All or none.
fn swap_all(model: &mut ModelDoc, edits: &mut [FieldEdit]) -> Result<()> {
    for index in 0..edits.len() {
        if let Err(error) = edits[index].swap(model) {
            edits[..index].iter_mut().rev().try_for_each(|edit| edit.swap(model))?;
            return Err(error);
        }
    }
    Ok(())
}

fn editable(model: &ModelDoc, object: u32) -> Result<&dyn Object> {
    if model.is_edge_of_map() && model.index(ObjectKind::Edge, object).is_some() {
        return Err(AppError::refused("The EDGE file of a map isn't saved with the model"));
    }
    model.object(object).ok_or_else(gone)
}

fn bone_fields(model: &ModelDoc, edits: &[FieldEdit]) -> Vec<BoneField> {
    let flver = model.flver();
    let of = |(edit, change): (usize, &FieldEdit)| {
        let [Step::Field(field)] = change.path().steps() else { return None };
        let (object, index) = model.place(change.object)?;
        let (kind, old) = match (object, field.as_str()) {
            (ObjectKind::Node, "ParentIndex") => (BoneFieldKind::NodeParent, flver.nodes[index].parent_index),
            (ObjectKind::Dummy, "ParentBoneIndex") => {
                (BoneFieldKind::DummyParent, flver.dummies[index].parent_bone_index)
            }
            (ObjectKind::Dummy, "AttachBoneIndex") => {
                (BoneFieldKind::DummyAttach, flver.dummies[index].attach_bone_index)
            }
            _ => return None,
        };
        Some(BoneField { edit, kind, index, old })
    };
    edits.iter().enumerate().filter_map(of).collect()
}

/// Gives bones their old parent again when the new one doesn't exist or makes a circle, and says which they are and what
/// was refused, in the order of the edits.
fn refuse_circles(flver: &mut Flver2, parents: &mut Vec<BoneField>) -> Vec<(BoneField, i16)> {
    let mut refused: Vec<(BoneField, i16)> = Vec::new();
    loop {
        let before = refused.len();
        parents.retain(|bone| {
            let new = flver.nodes[bone.index].parent_index;
            // One that is there twice
            let is_refused = || refused.iter().any(|(other, _)| other.index == bone.index);
            let is_fine = if new == bone.old { !is_refused() } else { can_be_under(&flver.nodes, bone.index, new) };
            if !is_fine {
                flver.nodes[bone.index].parent_index = bone.old;
                refused.push((*bone, new));
            }
            is_fine
        });
        // The old parent of one can make a circle with the new one of another. C# leaves that in the model
        if refused.len() == before {
            refused.sort_by_key(|(bone, _)| bone.edit);
            return refused;
        }
    }
}

/// Moves bones to the chains of their new parents, one after the other. Until its turn a bone has the parent that its links
/// are of. In C# they all have the new one already, and one that isn't linked at the top yet can be taken for the first there.
fn move_bones(flver: &mut Flver2, bones: &[BoneField]) -> Vec<IndexChanges> {
    let mut moves = Vec::with_capacity(bones.len());
    for bone in bones {
        let parent = &mut flver.nodes[bone.index].parent_index;
        // One that is there twice moves once
        if *parent != bone.old {
            moves.push((bone, std::mem::replace(parent, bone.old)));
        }
    }
    let mut links = Vec::with_capacity(moves.len());
    for (bone, new) in moves {
        flver.nodes[bone.index].parent_index = new;
        links.push(move_to_chain(flver, bone.index, bone.old, new));
    }
    links
}

/// What follows from the new bone of a dummy (`ApplyParentChange`). `is_set`: the same edits say whether it follows the bone.
fn follow(model: &mut ModelDoc, field: BoneField, is_set: bool) -> Vec<Followed> {
    let BoneField { kind, index, old, .. } = field;
    let dummy = &model.flver().dummies[index];
    let new = if kind == BoneFieldKind::DummyParent { dummy.parent_bone_index } else { dummy.attach_bone_index };
    if new == old {
        return Vec::new();
    }
    let mut followed = vec![Followed::Links(mark_owners(model, &[new]))];
    // A dummy follows its attach bone exactly when it has one
    if kind == BoneFieldKind::DummyAttach && !is_set {
        let object = model.objects(ObjectKind::Dummy)[index];
        let mut edit = FieldEdit::set_field(object, "FollowAttachBone", new != -1);
        // The field is there and takes any bool
        if edit.swap(model).is_ok() {
            followed.push(Followed::Edit(edit));
        }
    }
    followed
}

/// In the games every bone that a dummy names is marked.
pub(super) fn mark_owners(model: &mut ModelDoc, bones: &[i16]) -> IndexChanges {
    let count = model.flver().nodes.len();
    let bones: Vec<_> =
        bones.iter().filter_map(|bone| usize::try_from(*bone).ok()).filter(|bone| *bone < count).collect();
    mark_dummy_owners(model.flver_mut(), &bones)
}

pub(crate) fn gone() -> AppError {
    AppError::not_found("The object isn't in the model anymore")
}
