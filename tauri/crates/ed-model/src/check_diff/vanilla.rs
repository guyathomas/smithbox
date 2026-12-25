use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_assets::flver::flver2::Flver2;
use sb_contract::event::ViewChange;
use sb_contract::{
    Action, AppError, Changes, Description, DocId, ErrorCode, Part, Project, Registry, Result, TaskContext,
    VanillaStatus,
};
use sb_edit::{Compound, Edit};
use sb_fields::Value;
use sb_maps::query_core::short_text;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::diff::{Change, ChangedField, ModelDiff, Pairs, Reference, KINDS};
use crate::model_core::{history, text, vanilla_flver, ModelBank, ModelDoc, ModelObject, ModelViews, ObjectKind};
use crate::model_edits::ReplaceGeometry;
use crate::model_edits::{gone, name_dummy, name_mesh, name_object, AddObject, EditFields, FieldEdit, OfView};

pub(super) fn register(r: &mut Registry) {
    r.task("model/vanilla/read", |cx, args: OfView| read_vanilla(&cx, args.view));
    r.query("model/vanilla/compare", compare);
    r.edit("model/vanilla/revert", revert);
    r.edit("model/vanilla/restore", restore);
}

/// The models of the game, for those that views show. They are read when somebody asks for the first time.
#[derive(Default)]
struct VanillaModels(HashMap<DocId, Vanilla>);

impl Part for VanillaModels {}

struct Vanilla {
    /// `None` when the game doesn't have the model, or it can't be read.
    flver: Option<Arc<Flver2>>,
    /// Of the last state of the model that somebody asked about.
    pairs: Mutex<Option<Arc<Pairs>>>,
}

/// Reads the game's model for the one that a view shows, if that wasn't done yet. False when there is none. Why it can't be
/// read is in the log then.
pub fn read_vanilla(cx: &TaskContext, view: u32) -> Result<bool> {
    let shown = cx.read(|project| {
        let Some(doc) = shown(project, view)? else { return Ok(None) };
        Ok(Some((doc.id, doc.container, doc.name.clone(), known(project, doc.id).map(|known| known.flver.is_some()))))
    })?;
    let Some((model, container, name, known)) = shown else { return Ok(false) };
    if let Some(known) = known {
        return Ok(known);
    }
    let flver = match vanilla_flver(cx, container, &name) {
        Ok(flver) => flver.map(Arc::new),
        Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
        Err(error) => {
            tracing::error!("{error}");
            None
        }
    };
    let has_vanilla = flver.is_some();
    cx.edit(|project| {
        let views = project.parts.get::<ModelViews>()?;
        // It can have been closed since. Those that no view shows anymore take room for nothing
        let open: Vec<_> = views.open_views().filter_map(|(_, view)| view.model()).collect();
        if !project.parts.contains::<VanillaModels>() {
            project.parts.insert(VanillaModels::default());
        }
        let models = &mut project.parts.get_mut::<VanillaModels>()?.0;
        models.insert(model, Vanilla { flver, pairs: Mutex::default() });
        models.retain(|model, _| open.contains(model));
        ModelViews::emit(project, view, ViewChange::Filter);
        Ok(())
    })?;
    Ok(has_vanilla)
}

/// A model was closed.
pub(crate) fn forget_vanilla(project: &mut Project, model: DocId) {
    if let Ok(models) = project.parts.get_mut::<VanillaModels>() {
        models.0.remove(&model);
    }
}

fn shown(project: &Project, view: u32) -> Result<Option<&ModelDoc>> {
    let model = project.parts.get::<ModelViews>()?.get(view)?.model();
    Ok(model.and_then(|model| project.parts.get::<ModelBank>().ok()?.doc(model)))
}

fn known(project: &Project, model: DocId) -> Option<&Vanilla> {
    project.parts.get::<VanillaModels>().ok()?.0.get(&model)
}

/// How a model differs from that of the game. `None` when that wasn't read, or there is none.
pub fn vanilla_diff(project: &Project, doc: &ModelDoc) -> Option<ModelDiff> {
    let vanilla = known(project, doc.id)?;
    let flver = vanilla.flver.as_ref()?;
    let mut pairs = vanilla.pairs.lock();
    if let Some(diff) = pairs.as_ref().and_then(|pairs| ModelDiff::again(doc.flver(), pairs)) {
        return Some(diff);
    }
    let diff = ModelDiff::new(doc.flver(), flver);
    *pairs = Some(diff.pairs().clone());
    Some(diff)
}

/// For the contents of a model: how its objects compare with the game's, if the settings show that.
pub(crate) struct Marks {
    diff: Option<ModelDiff>,
    /// What an object has without a comparison.
    others: VanillaStatus,
}

impl Marks {
    pub(crate) fn new(project: &Project, doc: &ModelDoc) -> Self {
        let is_shown = project.shared.get::<Settings>().model_editor.ModelEditor_Vanilla_Highlight;
        let known = known(project, doc.id).filter(|_| is_shown);
        Self {
            diff: known.and_then(|_| vanilla_diff(project, doc)),
            others: known.map_or(VanillaStatus::None, |_| VanillaStatus::NoVanilla),
        }
    }

    pub(crate) fn of(&self, (kind, index): (ObjectKind, usize)) -> VanillaStatus {
        match &self.diff {
            _ if !KINDS.contains(&kind) => VanillaStatus::None,
            None => self.others,
            Some(diff) if diff.pair(kind, index).is_none() => VanillaStatus::Added,
            Some(diff) if diff.differs(kind, index) => VanillaStatus::Modified,
            Some(_) => VanillaStatus::Unchanged,
        }
    }
}

/// Whether the settings want the comparison of a model that wasn't made yet.
pub(crate) fn needs_vanilla(project: &Project, doc: &ModelDoc) -> bool {
    project.shared.get::<Settings>().model_editor.ModelEditor_Vanilla_Highlight && known(project, doc.id).is_none()
}

/// The model of a view beside that of the game.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ComparedModel")]
pub struct Comparison {
    /// The model. Null when the view shows none.
    pub name: Option<String>,
    /// Null until `model/vanilla/read` was called for the model. The rest is empty unless it is true.
    pub has_vanilla: Option<bool>,
    pub counts: Vec<Counts>,
    pub modified: Vec<ComparedObject>,
    pub added: Vec<ComparedObject>,
    /// Those of the game that the model doesn't have.
    pub removed: Vec<RemovedObject>,
    /// The first selected object that can be compared, or else the model itself with its header.
    pub selected: Option<SelectedObject>,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ModelObjectCounts")]
pub struct Counts {
    pub kind: ObjectKind,
    pub current: usize,
    pub vanilla: usize,
    pub modified: usize,
    pub added: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ComparedModelObject")]
pub struct ComparedObject {
    pub object: u32,
    pub kind: ObjectKind,
    pub name: String,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "RemovedModelObject")]
pub struct RemovedObject {
    pub kind: ObjectKind,
    /// Its index in the model of the game, for `model/vanilla/restore`. A mesh can't be restored alone.
    pub index: usize,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(rename = "SelectedModelObject")]
pub struct SelectedObject {
    /// For `model/vanilla/revert`.
    pub object: u32,
    /// Null for the model.
    pub kind: Option<ObjectKind>,
    pub name: String,
    /// The game doesn't have it.
    pub added: bool,
    pub fields: Vec<FieldBeside>,
}

/// A field that isn't as in the game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ChangedModelField")]
pub struct FieldBeside {
    pub path: String,
    pub current: String,
    pub vanilla: String,
    /// The vertices and all that belongs to them.
    pub is_geometry: bool,
    pub can_revert: bool,
}

fn compare(project: &Project, args: OfView) -> Result<Comparison> {
    let Some(doc) = shown(project, args.view)? else { return Ok(Comparison::default()) };
    let has_vanilla = known(project, doc.id).map(|known| known.flver.is_some());
    let compared =
        Comparison { name: Some(doc.name.clone()), has_vanilla, docs: vec![doc.id], ..Comparison::default() };
    let Some(diff) = vanilla_diff(project, doc) else { return Ok(compared) };
    let view = project.parts.get::<ModelViews>()?.get(args.view)?;
    let words = project.shared.get::<Localization>();
    let (mut modified, mut added) = (Vec::new(), Vec::new());
    let mut counts = Vec::new();
    for kind in KINDS {
        let (modified_before, added_before) = (modified.len(), added.len());
        for (index, object) in doc.objects(kind).iter().copied().enumerate() {
            let list = match diff.pair(kind, index) {
                None => &mut added,
                Some(_) if diff.differs(kind, index) => &mut modified,
                Some(_) => continue,
            };
            let name = name_object(&words, doc, object);
            list.push(ComparedObject { object, kind, name, selected: view.is_selected(object) });
        }
        let removed = diff.removed().iter().filter(|(removed, _)| *removed == kind).count();
        let current = doc.objects(kind).len();
        let added = added.len() - added_before;
        // Each object of the game has a pair or was removed
        let vanilla = current - added + removed;
        counts.push(Counts { kind, current, vanilla, modified: modified.len() - modified_before, added, removed });
    }
    let removed = diff.removed().iter().map(|(kind, index)| RemovedObject {
        kind: *kind,
        index: *index,
        name: removed_name(&words, diff.vanilla(), *kind, *index),
    });
    let removed = removed.collect();
    let place = |object: &u32| doc.place(*object).filter(|(kind, _)| KINDS.contains(kind)).map(|at| (*object, at));
    let selected = match view.selection().iter().find_map(place) {
        Some((object, (kind, index))) => SelectedObject {
            object,
            kind: Some(kind),
            name: name_object(&words, doc, object),
            added: diff.pair(kind, index).is_none(),
            fields: beside(&words, diff.fields(kind, index)),
        },
        None => SelectedObject {
            object: doc.id.0,
            kind: None,
            name: words.get("MODEL_SaveCheck_Object_Model").to_owned(),
            added: false,
            fields: beside(&words, diff.model_fields()),
        },
    };
    Ok(Comparison { counts, modified, added, removed, selected: Some(selected), ..compared })
}

fn removed_name(words: &Localization, vanilla: &Flver2, kind: ObjectKind, index: usize) -> String {
    match kind {
        ObjectKind::Material => vanilla.materials[index].name.clone(),
        ObjectKind::Node => vanilla.nodes[index].name.clone(),
        ObjectKind::Dummy => name_dummy(words, vanilla.dummies[index].reference_id),
        _ => name_mesh(words, index),
    }
}

fn beside(words: &Localization, fields: Vec<ChangedField>) -> Vec<FieldBeside> {
    let none = || words.get("MODEL_Vanilla_None_Value").to_owned();
    let value = |value: &Value| match value {
        Value::Null => none(),
        value => short_text(value),
    };
    let reference = |reference: &Reference| match reference {
        Reference::None => none(),
        Reference::Name(name) => format!("\"{name}\""),
        Reference::Number(index) => format!("#{index}"),
    };
    let bones = |bones: &[Reference]| {
        const SHOWN: usize = 8;
        let shown = bones.iter().take(SHOWN).map(reference).collect::<Vec<_>>().join(", ");
        let rest = if bones.len() > SHOWN { format!(", … ({})", bones.len()) } else { String::new() };
        format!("[{shown}{rest}]")
    };
    let field = |ChangedField { path, change }| {
        let (current, vanilla) = match &change {
            Change::Value(current, vanilla) => (value(current), value(vanilla)),
            Change::Node(current, vanilla) | Change::Material(current, vanilla) => {
                (reference(current), reference(vanilla))
            }
            Change::Bones(current, vanilla) => (bones(current), bones(vanilla)),
            Change::Geometry(current, vanilla) => (current.clone(), vanilla.clone()),
            Change::Count(current, vanilla) => (current.to_string(), vanilla.to_string()),
        };
        FieldBeside {
            path: path.to_string(),
            current,
            vanilla,
            is_geometry: matches!(change, Change::Geometry(..)),
            can_revert: !matches!(change, Change::Count(..)),
        }
    };
    fields.into_iter().map(field).collect()
}

/// Sets an object back to what it is in the game, as one step.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "RevertModelObject")]
pub struct ToRevert {
    pub view: u32,
    /// Of `selected`.
    pub object: u32,
    /// Only this field. Null for all that can be set back. What can't is in the log then.
    pub path: Option<String>,
}

fn revert(project: &mut Project, args: ToRevert) -> Result<Option<Changes>> {
    project.take_back()?;
    let doc = shown(project, args.view)?.ok_or_else(gone)?;
    let words = project.shared.get::<Localization>();
    let missing = || AppError::not_found(words.format("MODEL_Vanilla_Tool_No_Vanilla", &[&doc.name]));
    let diff = vanilla_diff(project, doc).ok_or_else(missing)?;
    let (place, name) = match args.object == doc.id.0 {
        true => (None, words.get("MODEL_SaveCheck_Object_Model").to_owned()),
        false => (Some(doc.place(args.object).ok_or_else(gone)?), name_object(&words, doc, args.object)),
    };
    let mut fields = place.map_or_else(|| diff.model_fields(), |(kind, index)| diff.fields(kind, index));
    if let Some(path) = &args.path {
        fields.retain(|field| field.path.to_string() == *path);
    }
    let (mut edits, mut geometry, mut refused) = (Vec::new(), None, Vec::new());
    for field in &fields {
        match undone(&diff, place, field) {
            Ok(Undone::Value(value)) => edits.push(FieldEdit::set(args.object, field.path.clone(), value)),
            Ok(Undone::Geometry(found)) => geometry = Some(found),
            Err(reason) => refused.push(reason.text(&words)),
        }
    }
    let mut actions: Vec<Box<dyn Action>> = Vec::new();
    if let Some(action) = EditFields::new(project, doc.id, edits)? {
        actions.push(Box::new(action));
    }
    if let Some(geometry) = geometry {
        actions.push(Box::new(ReplaceGeometry::new(project, doc.id, args.object, geometry)?));
    }
    if let Some(reason) = refused.first() {
        let message = match &args.path {
            Some(path) => words.format("MODEL_Vanilla_Revert_Failed", &[path, reason]),
            None => words.format("MODEL_Vanilla_Revert_Skipped", &[&refused.len(), reason]),
        };
        if actions.is_empty() {
            return Err(AppError::refused(message));
        }
        tracing::error!("{message}");
    }
    let action: Box<dyn Action> = match (args.path, actions.len()) {
        (_, 0) => return Ok(None),
        (Some(_), 1) => actions.remove(0),
        _ => {
            let label = Description::new(words.format("MODEL_Vanilla_History_Revert", &[&name]));
            Box::new(Compound::new(label, actions))
        }
    };
    project.execute(history(args.view), action).map(Some)
}

enum Undone {
    Value(Value),
    Geometry(crate::model_edits::mesh_transform::MeshGeometry),
}

/// Why something can't be as in the game.
enum Refused {
    NoNode(String),
    NoMaterial(String),
    Missing(String),
    NotAlone,
}

impl Refused {
    fn text(&self, words: &Localization) -> String {
        match self {
            Self::NoNode(name) => words.format("MODEL_Vanilla_Revert_No_Node", &[name]),
            Self::NoMaterial(name) => words.format("MODEL_Vanilla_Revert_No_Material", &[name]),
            Self::Missing(what) => words.format("MODEL_Vanilla_Revert_Missing", &[what]),
            Self::NotAlone => words.get("MODEL_Vanilla_Revert_Not_Here").to_owned(),
        }
    }
}

/// What a field has to become.
fn undone(diff: &ModelDiff, place: Option<(ObjectKind, usize)>, field: &ChangedField) -> Result<Undone, Refused> {
    let is_mesh = matches!(place, Some((ObjectKind::Mesh, _)));
    let index = |index: i32| if is_mesh { Value::I32(index) } else { Value::I16(index as i16) };
    let value = match (&field.change, place) {
        (Change::Value(_, vanilla), _) => vanilla.clone(),
        (Change::Node(_, vanilla), _) => index(node_index(diff.current(), vanilla)?),
        (Change::Material(_, vanilla), _) => Value::I32(material_index(diff.current(), vanilla)?),
        (Change::Bones(_, vanilla), _) => {
            let bones = vanilla.iter().map(|bone| node_index(diff.current(), bone).map(Value::I32));
            Value::Array(bones.collect::<Result<_, _>>()?)
        }
        (Change::Geometry(..), Some((_, mesh))) => {
            return diff.vanilla_geometry(mesh).map(Undone::Geometry).map_err(Refused::Missing);
        }
        _ => return Err(Refused::NotAlone),
    };
    Ok(Undone::Value(value))
}

/// Where a bone of the game is in this model.
fn node_index(flver: &Flver2, reference: &Reference) -> Result<i32, Refused> {
    match reference {
        Reference::None => Ok(-1),
        Reference::Number(index) => Ok(*index),
        Reference::Name(name) => {
            let found = flver.nodes.iter().position(|node| node.name == *name);
            found.map(|index| index as i32).ok_or_else(|| Refused::NoNode(name.clone()))
        }
    }
}

fn material_index(flver: &Flver2, reference: &Reference) -> Result<i32, Refused> {
    match reference {
        Reference::None => Ok(-1),
        Reference::Number(index) => Ok(*index),
        Reference::Name(name) => {
            let found = flver.materials.iter().position(|material| material.name == *name);
            found.map(|index| index as i32).ok_or_else(|| Refused::NoMaterial(name.clone()))
        }
    }
}

/// Puts an object of the game that the model doesn't have at the end of its list.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "RestoreModelObject")]
pub struct ToRestore {
    pub view: u32,
    /// Of `removed`.
    pub kind: ObjectKind,
    pub index: usize,
}

fn restore(project: &mut Project, args: ToRestore) -> Result<Changes> {
    project.take_back()?;
    let doc = shown(project, args.view)?.ok_or_else(gone)?;
    let diff = vanilla_diff(project, doc).ok_or_else(gone)?;
    if !diff.removed().contains(&(args.kind, args.index)) {
        return Err(AppError::not_found("The model has this object again"));
    }
    let words = project.shared.get::<Localization>();
    let refused = |reason: String| AppError::refused(words.format("MODEL_Vanilla_Restore_Failed", &[&reason]));
    let vanilla = diff.vanilla();
    let node = |index: i16| -> Result<i16> {
        let found = node_index(diff.current(), &Reference::node(vanilla, index.into()));
        found.map(|index| index as i16).map_err(|reason| refused(reason.text(&words)))
    };
    let object = match args.kind {
        ObjectKind::Material => ModelObject::Material(vanilla.materials[args.index].clone()),
        ObjectKind::Node => {
            let mut bone = vanilla.nodes[args.index].clone();
            bone.parent_index = node(bone.parent_index)?;
            // It gets its links when it is added
            (bone.first_child_index, bone.next_sibling_index, bone.previous_sibling_index) = (-1, -1, -1);
            ModelObject::Node(bone)
        }
        ObjectKind::Dummy => {
            let mut dummy = vanilla.dummies[args.index].clone();
            dummy.parent_bone_index = node(dummy.parent_bone_index)?;
            dummy.attach_bone_index = node(dummy.attach_bone_index)?;
            ModelObject::Dummy(dummy)
        }
        _ => return Err(AppError::refused(text(project, "MODEL_Vanilla_Restore_Mesh", &[]))),
    };
    let name = removed_name(&words, vanilla, args.kind, args.index);
    let action = AddObject::new(project, doc.id, object)?;
    let action = action.named(words.format("MODEL_Vanilla_History_Restore", &[&name]));
    project.execute(history(args.view), Box::new(action))
}
