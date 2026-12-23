//! What the steps of the history are called (`ModelHistory.cs`). C# names them when the history is shown; here they keep the
//! name they had when they were made.

use sb_contract::{Description, Project};
use sb_fields::{FieldPath, Object, Step, Value as V};
use sb_settings::Localization;

use crate::model_core::{ModelDoc, ObjectKind};

/// Fields that only place an object.
const PLACING: [&str; 6] = ["Translation", "Rotation", "Scale", "Position", "Forward", "Upward"];

/// A key of `Model-Editor-History.json` that has one place for the objects.
pub(super) fn of_objects(project: &Project, key: &str, doc: &ModelDoc, objects: &[u32]) -> Description {
    let words = project.shared.get::<Localization>();
    Description::new(words.format(key, &[&name_objects(&words, doc, objects)]))
}

/// An object by its name, or else how many there are.
pub fn name_objects(words: &Localization, doc: &ModelDoc, objects: &[u32]) -> String {
    match objects {
        [object] => name_object(words, doc, *object),
        _ => words.format("MODEL_History_Objects", &[&objects.len()]),
    }
}

/// A bone or material by its name, a dummy by its reference ID, a mesh by its place.
pub fn name_object(words: &Localization, doc: &ModelDoc, object: u32) -> String {
    let named = |name: &str| match name {
        "" => words.get("MODEL_History_Unnamed").to_owned(),
        name => name.to_owned(),
    };
    let flver = doc.flver();
    match doc.place(object) {
        Some((ObjectKind::Node, index)) => named(&flver.nodes[index].name),
        Some((ObjectKind::Material, index)) => named(&flver.materials[index].name),
        Some((ObjectKind::Dummy, index)) => name_dummy(words, flver.dummies[index].reference_id),
        Some((ObjectKind::Mesh, index)) => name_mesh(words, index),
        _ => match doc.object(object) {
            Some(object) => {
                let name = &object.object_type().name;
                name.rsplit(['.', '+']).next().unwrap_or(name).to_owned()
            }
            None => named(""),
        },
    }
}

pub(super) fn name_dummy(words: &Localization, id: i16) -> String {
    words.format("MODEL_History_Dummy", &[&id])
}

pub(super) fn name_mesh(words: &Localization, index: usize) -> String {
    words.format("MODEL_History_Mesh", &[&index])
}

/// `fields` has those that were set, each once. An entry of a list within a list is `None`.
pub(super) fn of_fields(
    words: &Localization,
    doc: &ModelDoc,
    fields: &[Option<String>],
    objects: &[u32],
) -> Description {
    let objects = name_objects(words, doc, objects);
    let names: Vec<&str> = fields.iter().flatten().map(String::as_str).collect();
    if !names.is_empty() && names.iter().all(|name| PLACING.contains(name)) {
        return Description::new(words.format("MODEL_History_Transform", &[&objects]));
    }
    let fields = match names.len() {
        0 => words.get("MODEL_History_Field_Unnamed").to_owned(),
        1..=3 => names.join(", "),
        count => words.format("MODEL_History_Fields", &[&count]),
    };
    Description::new(words.format("MODEL_History_Set_Field", &[&fields, &objects]))
}

/// The C# property that a path sets: `NodeIndex` of `AllSkeletons[3].NodeIndex`, `BoneIndices` of `BoneIndices[2]`,
/// `Translation` of `Translation.X`.
pub(super) fn field_name(object: &dyn Object, path: &FieldPath) -> Option<String> {
    let mut steps = path.steps();
    if let [whole @ .., Step::Field(_)] = steps {
        let value = FieldPath::from(whole.to_vec()).get(object);
        if matches!(value, Ok(V::Vector2(_) | V::Vector3(_) | V::Vector4(_) | V::Quaternion(_) | V::Color(_))) {
            steps = whole;
        }
    }
    if let [list @ .., Step::Index(_)] = steps {
        steps = list;
    }
    match steps.last() {
        Some(Step::Field(name)) => Some(name.clone()),
        _ => None,
    }
}
