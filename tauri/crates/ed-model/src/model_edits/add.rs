//! What new dummies, bones and materials are like (`AddAction.cs`). They have the values that the games give such objects.

use std::collections::HashSet;

use sb_assets::flver::flver2::Material;
use sb_assets::flver::{Dummy, Node};
use sb_contract::{AppError, DocId, Project, Result};
use sb_io::{Color, Matrix4x4, Vector3};

use super::objects::AddObject;
use crate::model_core::pose::{bone_world_matrices, invert};
use crate::model_core::{text, ModelBank, ModelDoc, ModelObject, ObjectKind};

/// The only one of a kind among objects.
fn single(model: &ModelDoc, kind: ObjectKind, objects: &[u32]) -> Option<usize> {
    let mut all = objects.iter().filter_map(|object| model.index(kind, *object));
    all.next().filter(|_| all.next().is_none())
}

/// A dummy for the selected objects: in the group of a selected dummy, at its place; else on the selected bone, which it
/// follows; else at a point in the space of the viewport.
///
/// The games hang every dummy off a group node, its parent bone, whose space it is in. It is the one that most dummies on the
/// same attach bone have, or else most of the model.
pub fn new_dummy(project: &Project, doc: DocId, selected: &[u32], point: Vector3) -> Result<AddObject> {
    let display = project.parts.get::<ModelBank>()?.open(doc)?.display_rotation;
    new_dummy_in(project, doc, selected, point, display)
}

pub(super) fn new_dummy_in(
    project: &Project,
    doc: DocId,
    selected: &[u32],
    point: Vector3,
    display: sb_io::Quaternion,
) -> Result<AddObject> {
    let model = project.parts.get::<ModelBank>()?.open(doc)?;
    let flver = model.flver();
    let (nodes, dummies) = (&flver.nodes, &flver.dummies);
    if nodes.is_empty() {
        return Err(AppError::refused(text(project, "MODEL_Tools_Action_Add_Dummy_No_Nodes", &[])));
    }
    let world = bone_world_matrices(nodes);
    let world = |index: i16| usize::try_from(index).ok().and_then(|index| world.get(index)).copied();
    let world = |index: i16| world(index).unwrap_or(Matrix4x4::IDENTITY);

    let (parent, attach, place) = if let Some(index) = single(model, ObjectKind::Dummy, selected) {
        let source = &dummies[index];
        let parent = source.parent_bone_index;
        (parent, source.attach_bone_index, source.position.transform(&world(parent)))
    } else if let Some(bone) = single(model, ObjectKind::Node, selected) {
        let bone = bone as i16;
        (group_of(nodes, dummies, bone), bone, world(bone).translation())
    } else {
        let from_display = invert(&Matrix4x4::from_quaternion(display));
        let point = from_display.map_or(point, |from_display| point.transform(&from_display));
        (group_of(nodes, dummies, -1), -1, point)
    };

    // Unk34 is the same in all of a group, and Unk30 mostly goes up by three
    let group: Vec<_> = dummies.iter().filter(|dummy| dummy.parent_bone_index == parent).collect();
    let dummy = Dummy {
        position: place.transform(&invert(&world(parent)).unwrap_or(Matrix4x4::IDENTITY)),
        forward: Vector3::UNIT_Z,
        upward: Vector3::UNIT_Y,
        reference_id: next_id(dummies),
        parent_bone_index: parent,
        attach_bone_index: attach,
        follow_attach_bone: attach != -1,
        use_upward_vector: true,
        color: group.last().map_or(Color { a: 255, r: 255, g: 255, b: 255 }, |dummy| dummy.color),
        unk30: group.iter().map(|dummy| dummy.unk30).max().map_or(0, |max| max.wrapping_add(3)),
        unk34: group.first().map_or(0, |dummy| dummy.unk34),
    };
    AddObject::new(project, doc, ModelObject::Dummy(dummy))
}

/// Without a dummy in the model, its first root node.
fn group_of(nodes: &[Node], dummies: &[Dummy], attach: i16) -> i16 {
    let has_group = |dummy: &&Dummy| usize::try_from(dummy.parent_bone_index).is_ok_and(|parent| parent < nodes.len());
    let groups: Vec<_> = dummies.iter().filter(has_group).collect();
    let most_used = |groups: &mut dyn Iterator<Item = &Dummy>| {
        let mut counts: Vec<(i16, usize)> = Vec::new();
        for dummy in groups {
            match counts.iter_mut().find(|(parent, _)| *parent == dummy.parent_bone_index) {
                Some((_, count)) => *count += 1,
                None => counts.push((dummy.parent_bone_index, 1)),
            }
        }
        // The first of those used alike
        counts.into_iter().rev().max_by_key(|(_, count)| *count).map(|(parent, _)| parent)
    };
    let on_bone = most_used(&mut groups.iter().copied().filter(|dummy| dummy.attach_bone_index == attach));
    let root = || nodes.iter().position(|node| node.parent_index == -1).unwrap_or(0) as i16;
    on_bone.or_else(|| most_used(&mut groups.iter().copied())).unwrap_or_else(root)
}

/// The highest one if it is free, or the first free one after it.
fn next_id(dummies: &[Dummy]) -> i16 {
    let used: HashSet<i16> = dummies.iter().map(|dummy| dummy.reference_id).collect();
    let highest = used.iter().copied().max().unwrap_or(0);
    (highest..i16::MAX).find(|id| !used.contains(id)).unwrap_or(i16::MAX)
}

/// A bone at the origin of the selected one, or at the top. It is marked as unused, with an empty box, as in the games.
pub fn new_bone(project: &Project, doc: DocId, selected: &[u32]) -> Result<AddObject> {
    let model = project.parts.get::<ModelBank>()?.open(doc)?;
    let node = Node {
        name: unique_name(model.flver().nodes.iter().map(|node| &node.name[..]), "NewBone"),
        parent_index: single(model, ObjectKind::Node, selected).map_or(-1, |parent| parent as i16),
        bounding_box_min: Vector3::splat(f32::MAX),
        bounding_box_max: Vector3::splat(f32::MIN),
        flags: Node::DISABLED,
        ..Node::default()
    };
    AddObject::new(project, doc, ModelObject::Node(node))
}

/// A copy of the selected material, or of the first one, with a name of its own. Without one it is empty.
pub fn new_material(project: &Project, doc: DocId, selected: &[u32]) -> Result<AddObject> {
    let model = project.parts.get::<ModelBank>()?.open(doc)?;
    let materials = &model.flver().materials;
    let source = materials.get(single(model, ObjectKind::Material, selected).unwrap_or(0));
    let mut material = source.cloned().unwrap_or_else(|| Material { name: "NewMaterial".to_owned(), ..<_>::default() });
    material.name = unique_name(materials.iter().map(|material| &material.name[..]), &material.name);
    AddObject::new(project, doc, ModelObject::Material(material))
}

/// The name, or with the lowest number behind it that isn't taken.
fn unique_name<'a>(taken: impl Iterator<Item = &'a str>, name: &str) -> String {
    let taken: HashSet<String> = taken.map(str::to_lowercase).collect();
    let is_free = |name: &String| !taken.contains(&name.to_lowercase());
    let numbered = (1..).map(|number| format!("{name}_{number}"));
    std::iter::once(name.to_owned()).chain(numbered).find(is_free).unwrap_or_default()
}
