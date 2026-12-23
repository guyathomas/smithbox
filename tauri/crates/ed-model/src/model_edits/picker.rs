//! Fields that name a material or bone of the model by its index, which are picked from a list of names
//! (`ModelReferencePicker.cs`).

use std::collections::BTreeSet;

use sb_assets::flver::flver2::Flver2;
use sb_fields::Object;
use sb_settings::Localization;

use crate::model_core::{ModelDoc, ObjectKind};

/// What a field refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReferenceField {
    /// `Material` or `Node`.
    pub to: ObjectKind,
    /// Whether -1 can be picked, for none.
    pub has_none: bool,
    /// Those that follow the parents of the bones.
    pub is_read_only: bool,
}

/// `None` for a plain number. The bones that a bone of the skeletons links to are in that list, so they are one too.
pub fn reference_field(owner: &dyn Object, field: &str) -> Option<ReferenceField> {
    let ty = owner.object_type();
    let (to, has_none, is_read_only) = match (&*ty.name, field) {
        ("SoulsFormats.FLVER2+Mesh", "MaterialIndex") => (ObjectKind::Material, false, false),
        ("SoulsFormats.FLVER2+Mesh", "NodeIndex") => (ObjectKind::Node, true, false),
        ("SoulsFormats.FLVER+Node", "ParentIndex") => (ObjectKind::Node, true, false),
        ("SoulsFormats.FLVER+Node", "FirstChildIndex" | "NextSiblingIndex" | "PreviousSiblingIndex") => {
            (ObjectKind::Node, true, true)
        }
        ("SoulsFormats.FLVER+Dummy", "ParentBoneIndex") => (ObjectKind::Node, false, false),
        ("SoulsFormats.FLVER+Dummy", "AttachBoneIndex") => (ObjectKind::Node, true, false),
        ("SoulsFormats.FLVER2+SkeletonSet+Bone", "NodeIndex") => (ObjectKind::Node, true, false),
        _ => return None,
    };
    Some(ReferenceField { to, has_none, is_read_only })
}

/// `3: R_Hand`, also for an index that names nothing.
pub fn reference_label(words: &Localization, flver: &Flver2, to: ObjectKind, index: i32) -> String {
    let at = usize::try_from(index).ok();
    let name = match to {
        ObjectKind::Material => at.and_then(|at| flver.materials.get(at)).map(|material| &material.name),
        _ => at.and_then(|at| flver.nodes.get(at)).map(|node| &node.name),
    };
    let name = match name {
        Some(name) => name,
        None if index < 0 => words.get("MODEL_Properties_Reference_None"),
        None => words.get("MODEL_Properties_Reference_Missing"),
    };
    format!("{index}: {name}")
}

/// Something that can be picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceChoice {
    pub index: i32,
    pub label: String,
    /// A bone can't be under itself, nor under one below it.
    pub is_blocked: bool,
}

/// What a field of an object can be set to.
pub fn reference_choices(
    words: &Localization,
    model: &ModelDoc,
    object: u32,
    field: ReferenceField,
) -> Vec<ReferenceChoice> {
    let flver = model.flver();
    let blocked = match model.index(ObjectKind::Node, object) {
        Some(node) if field.to == ObjectKind::Node => self_and_descendants(flver, node),
        _ => BTreeSet::new(),
    };
    let choice = |index: i32| ReferenceChoice {
        index,
        label: reference_label(words, flver, field.to, index),
        is_blocked: usize::try_from(index).is_ok_and(|index| blocked.contains(&index)),
    };
    let none = field.has_none.then_some(-1);
    none.into_iter().chain(0..model.objects(field.to).len() as i32).map(choice).collect()
}

/// A bone and those below it. A child can come before its parent.
pub fn self_and_descendants(flver: &Flver2, node: usize) -> BTreeSet<usize> {
    let mut found = BTreeSet::from([node]);
    let mut next = vec![node];
    let mut children = vec![Vec::new(); flver.nodes.len()];
    for (index, node) in flver.nodes.iter().enumerate() {
        if let Some(of) = usize::try_from(node.parent_index).ok().and_then(|parent| children.get_mut(parent)) {
            of.push(index);
        }
    }
    while let Some(node) = next.pop() {
        next.extend(children.get(node).into_iter().flatten().copied().filter(|child| found.insert(*child)));
    }
    found
}
