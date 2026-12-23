//! The jump and drop links of DS3, BB and Sekiro: user edge setups, which the game turns into user edges when it loads the
//! navmesh. ER's files keep setups too, beside the user edges made from them.
//!
//! How the game's setups sit:
//!
//! - Every setup of BB and Sekiro and most of DS3 are in the mesh's own space, the rest in world space.
//! - Box A is on a ledge: its centre a little inside a boundary edge of the mesh, at the edge's height, its x axis along
//!   the edge. Box B is where the link lands, at the height of the surface there, turned as box A is.
//! - Links from A to B are drops, with cost and user data 0. Links both ways are the same in DS3 and BB, and in Sekiro
//!   cost 0.9 times the distance between the boxes, with user data 1.

use std::sync::Arc;

use sb_havok::{HavokDocument, ObjectGraph, ObjectId};
use sb_hkgeom::nav::{self, user_edge_direction, NavMesh, UserEdgeSetup};
use sb_io::{Matrix4x4, Result, Vector3, Vector4};

use super::edit::reload;
use super::mesh::{edge, edges_of};
use super::tree::root_container;
use super::{profile, EditError, EditResult, FileChange, NavGameProfile, NavMeshExt, NavmeshFile, NO_FACE};

/// The name and class name the game's files give the setups, the last of the root's objects.
const ARRAY_NAME: &str = "hkaiUserEdgeSetupArray";

const NO_ARRAY: EditError = EditError::Refused("MAP_Navigation_Setup_Error_No_Array");

/// The object that holds a file's setups.
pub fn array_of(objects: &ObjectGraph) -> Option<ObjectId> {
    objects.objects_of(ARRAY_NAME).next().map(|(id, _)| id)
}

/// The setups of a navmesh file; none if it has no list of them.
pub fn setups_of(objects: &ObjectGraph) -> Result<Vec<UserEdgeSetup>> {
    array_of(objects).map_or(Ok(Vec::new()), |array| nav::user_edge_setups(objects, array))
}

fn is_sekiro(profile: &NavGameProfile) -> bool {
    profile.game == profile::SDT.game
}

/// A setup from a face of a mesh to a point, both in the mesh's space: box A on the face's boundary edge nearest the start
/// point, a little inside it and along it, and box B at the target, turned the same way. `None` when the face has no
/// boundary edge, as a link starts at a ledge.
pub fn make(
    mesh: &NavMesh,
    start_face: usize,
    start: Vector3,
    target: Vector3,
    is_both_ways: bool,
    profile: &NavGameProfile,
) -> Result<Option<UserEdgeSetup>> {
    let Some(face) = mesh.faces.get(start_face) else { return Ok(None) };
    let centre = mesh.face_centre(start_face)?;
    // The distance, the nearest point and the direction of an edge
    let mut best: Option<(f32, Vector3, Vector3)> = None;

    for k in edges_of(face) {
        let edge = edge(mesh, k)?;
        if edge.opposite_face != NO_FACE {
            continue;
        }
        let a = mesh.vertex(edge.a)?;
        let ab = mesh.vertex(edge.b)? - a;
        if ab.length_squared() < 1e-8 {
            continue;
        }
        let t = ((start - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
        let point = a + ab * t;
        let distance = start.distance(point);
        if distance < best.map_or(f32::MAX, |(distance, ..)| distance) {
            best = Some((distance, point, Vector3::new(ab.x, 0.0, ab.z).normalize()));
        }
    }
    let Some((_, on_edge, along)) = best.filter(|&(.., along)| along != Vector3::ZERO) else { return Ok(None) };

    // Into the face from the edge, level
    let mut inward = Vector3::new(-along.z, 0.0, along.x);
    if inward.dot(Vector3::new(centre.x - on_edge.x, 0.0, centre.z - on_edge.z)) < 0.0 {
        inward = -inward;
    }

    // The medians of the game's files
    let (inset, half_extents) = if is_sekiro(profile) {
        (0.92, Vector4::new(0.786, 0.929, 0.821, 0.0))
    } else {
        (0.3, Vector4::new(0.5, 0.6, 0.5, 0.0))
    };
    let from = on_edge + inward * inset;
    let place = |position| turn(along) * Matrix4x4::from_translation(position);
    let (cost, user_data) =
        if is_both_ways && is_sekiro(profile) { (0.9 * from.distance(target), 1) } else { (0.0, 0) };

    Ok(Some(UserEdgeSetup {
        transform_a: place(from),
        half_extents_a: half_extents,
        transform_b: place(target),
        half_extents_b: half_extents,
        user_data_a: user_data,
        user_data_b: user_data,
        cost_a_to_b: cost,
        cost_b_to_a: cost,
        world_up_a: Vector4::UNIT_Y,
        world_up_b: Vector4::UNIT_Y,
        direction: if is_both_ways { user_edge_direction::BIDIRECTIONAL } else { user_edge_direction::A_TO_B },
        world_space: false,
        force_align: true,
    }))
}

/// A rotation whose x axis runs along a level direction, y up.
fn turn(along: Vector3) -> Matrix4x4 {
    let z = along.cross(Vector3::UNIT_Y);
    let row = |v: Vector3| Vector4::new(v.x, v.y, v.z, 0.0);
    Matrix4x4::from_rows([row(along), Vector4::UNIT_Y, row(z), Vector4::UNIT_W])
}

/// A copy of a file with a setup added. A file without a list of setups gets one, as the root's last object.
pub fn add(file: &NavmeshFile, setup: Option<&UserEdgeSetup>) -> EditResult<FileChange> {
    let setup = setup.ok_or(EditError::Refused("MAP_Navigation_Setup_Error_No_Ledge"))?;
    let mut copy = HavokDocument::clone(&file.document);
    let array = match (array_of(&copy.objects), root_container(&copy)) {
        (Some(array), _) => array,
        (None, Some(root)) => nav::add_user_edge_setups(&mut copy.objects, root, ARRAY_NAME, ARRAY_NAME)?,
        (None, None) => return Err(NO_ARRAY),
    };
    nav::add_user_edge_setup(&mut copy.objects, array, setup)?;
    changed(file, copy)
}

/// A copy of a file without one of its setups.
pub fn remove(file: &NavmeshFile, index: usize) -> EditResult<FileChange> {
    let mut copy = HavokDocument::clone(&file.document);
    let array = array_of(&copy.objects).ok_or(NO_ARRAY)?;
    let count = nav::user_edge_setups(&copy.objects, array)?.len();
    if index >= count {
        return Err(NO_ARRAY);
    }
    nav::remove_user_edge_setup(&mut copy.objects, array, index)?;
    // No game file keeps an empty list of setups
    if let Some(root) = root_container(&copy).filter(|_| count == 1) {
        nav::keep_only_variants(&mut copy.objects, root, |_, object| object != Some(array))?;
    }
    changed(file, copy)
}

fn changed(file: &NavmeshFile, copy: HavokDocument) -> EditResult<FileChange> {
    let after = Some(Arc::new(reload(&copy)?));
    Ok(FileChange { name: file.name.clone(), before: Some(file.document.clone()), after })
}
