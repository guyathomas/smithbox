//! Moves of the selected objects as one step: with the gizmo, to the camera, or under another bone.

use std::collections::HashSet;

use sb_contract::{Action, AppError, DocId, Project, Result};
use sb_edit::Compound;
use sb_io::{Matrix4x4, Quaternion, Vector3};
use sb_project::project_model::ProjectModel;
use sb_settings::Localization;

use super::describe::{name_object, of_objects};
use super::fields::{gone, EditFields, FieldEdit};
use super::mesh_transform::drawn_center;
use super::meshes::MoveMeshes;
use super::picker::self_and_descendants;
use crate::model_core::pose::{
    bone_world_matrices, invert, matrix_to_euler_xzy, mesh_gizmo_pose, mesh_movement, DummyChange, NodeChange, Placed,
    Pose,
};
use crate::model_core::{parent, text, ModelBank, ModelDoc, ObjectKind};

fn placed(model: &ModelDoc, object: u32) -> Option<Placed> {
    match model.place(object)? {
        (ObjectKind::Node, index) => Some(Placed::Node(index)),
        (ObjectKind::Dummy, index) => Some(Placed::Dummy(index)),
        _ => None,
    }
}

pub(super) fn has_transform(model: &ModelDoc, object: u32) -> bool {
    matches!(model.place(object), Some((ObjectKind::Node | ObjectKind::Dummy | ObjectKind::Mesh, _)))
}

/// The bones, dummies and meshes of these that move on their own: one under another of them moves with that.
pub fn movable(model: &ModelDoc, objects: &[u32]) -> Vec<u32> {
    let chosen: HashSet<u32> = objects.iter().copied().filter(|&object| has_transform(model, object)).collect();
    let follows = |object: u32| {
        let mut seen = HashSet::from([object]);
        let mut next = parent(model, object);
        while let Some(above) = next.filter(|above| seen.insert(*above)) {
            if chosen.contains(&above) {
                return true;
            }
            next = parent(model, above);
        }
        false
    };
    let mut seen = HashSet::new();
    objects
        .iter()
        .copied()
        .filter(|object| chosen.contains(object) && seen.insert(*object) && !follows(*object))
        .collect()
}

/// Where the gizmo sits for an object, in the space of the viewport. `None` for one that has no place.
pub fn gizmo_pose(project: &Project, doc: DocId, object: u32) -> Result<Option<Pose>> {
    let display = project.parts.get::<ModelBank>()?.open(doc)?.display_rotation;
    gizmo_pose_in(project, doc, object, display)
}

pub(crate) fn gizmo_pose_in(project: &Project, doc: DocId, object: u32, display: Quaternion) -> Result<Option<Pose>> {
    let model = project.parts.get::<ModelBank>()?.open(doc)?;
    let bones = match model.place(object) {
        Some((ObjectKind::Mesh, _)) => bone_world_matrices(&model.flver().nodes),
        _ => Vec::new(),
    };
    gizmo_pose_with(project, model, &bones, object, display)
}

/// `bones` are the places of all nodes, which take a while to find. Only a mesh needs them.
fn gizmo_pose_with(
    project: &Project,
    model: &ModelDoc,
    bones: &[Matrix4x4],
    object: u32,
    display: Quaternion,
) -> Result<Option<Pose>> {
    let flver = model.flver();
    if let Some(mesh) = model.index(ObjectKind::Mesh, object) {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let center = drawn_center(flver, bones, mesh, game).unwrap_or(Vector3::ZERO);
        return Ok(Some(mesh_gizmo_pose(center, display)));
    }
    Ok(placed(model, object).and_then(|placed| placed.gizmo_pose(flver, display)))
}

/// What a drag of the gizmo from one pose to another does to objects, in the space of the viewport
/// (`ModelEntity.GetUpdateTransformAction`). `None` when that is nothing.
pub fn transform(
    project: &Project,
    doc: DocId,
    objects: &[u32],
    from: &Pose,
    to: &Pose,
    with_scale: bool,
) -> Result<Option<Box<dyn Action>>> {
    let display = project.parts.get::<ModelBank>()?.open(doc)?.display_rotation;
    transform_in(project, doc, objects, from, to, with_scale, display)
}

/// A parked model can be moved to another view. Use the rotation of the view that began the drag.
pub(crate) fn transform_in(
    project: &Project,
    doc: DocId,
    objects: &[u32],
    from: &Pose,
    to: &Pose,
    with_scale: bool,
    display: Quaternion,
) -> Result<Option<Box<dyn Action>>> {
    if from == to {
        return Ok(None);
    }
    let model = project.parts.get::<ModelBank>()?.open(doc)?;
    let flver = model.flver();
    let objects = movable(model, objects);
    let mut edits = Vec::new();
    for &object in &objects {
        let Some(placed) = placed(model, object) else { continue };
        let Some(pose) = placed.dragged(flver, display, from, to) else { continue };
        match placed {
            Placed::Node(index) => {
                let Some(new) = NodeChange::new(&flver.nodes[index], &pose, with_scale) else { continue };
                edits.push(FieldEdit::set_field(object, "Translation", new.translation));
                edits.extend(new.rotation.map(|rotation| FieldEdit::set_field(object, "Rotation", rotation)));
                edits.extend(new.scale.map(|scale| FieldEdit::set_field(object, "Scale", scale)));
            }
            Placed::Dummy(index) => {
                let Some(new) = DummyChange::new(&flver.dummies[index], &pose) else { continue };
                edits.push(FieldEdit::set_field(object, "Position", new.position));
                if let Some((forward, upward)) = new.directions {
                    edits.push(FieldEdit::set_field(object, "Forward", forward));
                    edits.push(FieldEdit::set_field(object, "Upward", upward));
                }
            }
        }
    }
    let meshes = match mesh_movement(display, from, to) {
        Some(movement) if movement != Matrix4x4::IDENTITY => MoveMeshes::new(project, doc, &objects, movement)?,
        _ => None,
    };
    let fields = EditFields::new(project, doc, edits)?;
    Ok(match (fields, meshes) {
        (Some(fields), Some(meshes)) => {
            let description = of_objects(project, "MODEL_History_Transform", model, &objects);
            Some(Box::new(Compound::new(description, vec![Box::new(fields), Box::new(meshes)])))
        }
        (Some(fields), None) => Some(Box::new(fields)),
        (None, Some(meshes)) => Some(Box::new(meshes)),
        (None, None) => None,
    })
}

/// Moves objects together so that their middle is at a point in the space of the viewport (`PullToCameraAction.cs`). `None`
/// when none of them has a place, or they are there already.
///
/// When the gizmo is set to sit in the middle of what is drawn, C# takes that for bones and dummies. Only the viewport knows it.
pub fn pull_to(project: &Project, doc: DocId, objects: &[u32], point: Vector3) -> Result<Option<Box<dyn Action>>> {
    let display = project.parts.get::<ModelBank>()?.open(doc)?.display_rotation;
    pull_to_in(project, doc, objects, point, display, |_| None)
}

pub(crate) fn pull_to_in(
    project: &Project,
    doc: DocId,
    objects: &[u32],
    point: Vector3,
    display: Quaternion,
    marker_center: impl Fn(u32) -> Option<Vector3>,
) -> Result<Option<Box<dyn Action>>> {
    let model = project.parts.get::<ModelBank>()?.open(doc)?;
    let objects = movable(model, objects);
    let bones = bone_world_matrices(&model.flver().nodes);
    let mut sum = Vector3::ZERO;
    for object in &objects {
        sum += match marker_center(*object) {
            Some(center) => center,
            None => {
                gizmo_pose_with(project, model, &bones, *object, display)?.map_or(Vector3::ZERO, |pose| pose.position)
            }
        };
    }
    if objects.is_empty() {
        return Ok(None);
    }
    let from = Pose { position: sum / objects.len() as f32, ..Pose::IDENTITY };
    transform_in(project, doc, &objects, &from, &Pose { position: point, ..Pose::IDENTITY }, false, display)
}

/// Puts a bone or dummy under another bone, where it keeps its place in the model (`ReparentAction.cs`). A bone without a
/// parent is at the top. The bind pose of a skinned mesh stays. `None` when it is there already.
pub fn reparent(project: &Project, doc: DocId, object: u32, bone: Option<u32>) -> Result<Option<EditFields>> {
    let model = project.parts.get::<ModelBank>()?.open(doc)?;
    let flver = model.flver();
    let new = bone.map_or(Ok(-1), |bone| bone_index(model, bone))?;
    let world = bone_world_matrices(&flver.nodes);
    let of = |index: i16| usize::try_from(index).ok().and_then(|index| world.get(index)).copied();
    let to_parent = invert(&of(new).unwrap_or(Matrix4x4::IDENTITY));

    let Some(placed) = placed(model, object) else {
        // Others have no bone
        return model.place(object).map(|_| None).ok_or_else(gone);
    };
    let edits = match placed {
        Placed::Node(index) => {
            let node = &flver.nodes[index];
            if node.parent_index == new {
                return Ok(None);
            }
            if usize::try_from(new).is_ok_and(|new| self_and_descendants(flver, index).contains(&new)) {
                let parent = &flver.nodes[new as usize].name;
                let message = text(project, "MODEL_Contents_Drop_Into_Own_Child", &[&node.name, parent]);
                return Err(AppError::refused(message));
            }
            let mut edits = vec![FieldEdit::set_field(object, "ParentIndex", new)];
            let parts = to_parent.map(|to_parent| (world[index] * to_parent).decompose());
            if let Some((parts, rotation)) = parts.and_then(|parts| Some((parts, parts.rotation?))) {
                let rotation = matrix_to_euler_xzy(&Matrix4x4::from_quaternion(rotation));
                edits.push(FieldEdit::set_field(object, "Translation", parts.translation));
                edits.push(FieldEdit::set_field(object, "Rotation", rotation));
                edits.push(FieldEdit::set_field(object, "Scale", parts.scale));
            }
            edits
        }
        Placed::Dummy(index) => {
            let dummy = &flver.dummies[index];
            if dummy.parent_bone_index == new {
                return Ok(None);
            }
            let mut edits = vec![FieldEdit::set_field(object, "ParentBoneIndex", new)];
            if let Some(to_parent) = to_parent {
                let movement = of(dummy.parent_bone_index).unwrap_or(Matrix4x4::IDENTITY) * to_parent;
                edits.push(FieldEdit::set_field(object, "Position", dummy.position.transform(&movement)));
                edits.push(FieldEdit::set_field(object, "Forward", dummy.forward.transform_normal(&movement)));
                edits.push(FieldEdit::set_field(object, "Upward", dummy.upward.transform_normal(&movement)));
            }
            edits
        }
    };
    let words = project.shared.get::<Localization>();
    let parent = match bone {
        Some(bone) => name_object(&words, model, bone),
        None => words.get("MODEL_History_Top_Level").to_owned(),
    };
    let name = words.format("MODEL_History_Reparent", &[&name_object(&words, model, object), &parent]);
    Ok(EditFields::new(project, doc, edits)?.map(|edit| edit.named(name)))
}

fn bone_index(model: &ModelDoc, bone: u32) -> Result<i16> {
    match model.place(bone).ok_or_else(gone)? {
        (ObjectKind::Node, index) => i16::try_from(index).map_err(|error| AppError::invalid(error.to_string())),
        _ => Err(AppError::invalid("Only a bone can have others under it")),
    }
}

/// Lets a dummy follow another bone, or none. It stays where it is.
pub fn attach(project: &Project, doc: DocId, dummy: u32, bone: Option<u32>) -> Result<Option<EditFields>> {
    let model = project.parts.get::<ModelBank>()?.open(doc)?;
    model.index(ObjectKind::Dummy, dummy).ok_or_else(gone)?;
    let new = bone.map_or(Ok(-1), |bone| bone_index(model, bone))?;
    EditFields::new(project, doc, vec![FieldEdit::set_field(dummy, "AttachBoneIndex", new)])
}
