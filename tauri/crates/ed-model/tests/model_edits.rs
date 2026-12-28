//! What the edits do to a model, their undo and their commands. The maths and the indices are in `model_edits_math.rs`.

mod world;

use std::collections::{BTreeMap, BTreeSet};

use ed_model::model_core::pose::{bone_world_matrices, Pose};
use ed_model::model_core::*;
use ed_model::model_edits::mesh_transform::MeshGeometry;
use ed_model::model_edits::*;
use sb_assets::flver::flver2::{Flver2, Material};
use sb_assets::flver::{Dummy, Node};
use sb_contract::list::SelectMode;
use sb_contract::*;
use sb_edit::testing::{assert_undo, Reports};
use sb_edit::{Compound, Edit};
use sb_fields::{FieldPath, Value};
use sb_io::{Matrix4x4, Quaternion, SoulsFile, Vector3};
use sb_settings::Localization;
use serde_json::json;
use world::*;

const VIEW: u32 = 0;

#[test]
fn bindings_are_current() {
    assert_bindings("ed-model/model_edits", ed_model::model_edits::register);
}

/// The model as it would be saved, and the ids of all objects.
fn snapshot(project: &Project) -> Vec<(Vec<u8>, Vec<u32>)> {
    let docs = bank(project).docs();
    docs.map(|doc| (doc.flver().to_bytes().unwrap(), doc.all_objects().collect())).collect()
}

fn check(world: &World, action: impl Action + 'static) -> Reports {
    check_boxed(world, Box::new(action))
}

fn check_boxed(world: &World, action: Box<dyn Action>) -> Reports {
    world.edit(|project| {
        // As in C#, a model that was edited stays unsaved when the edit is undone
        for doc in bank(project).docs().map(|doc| doc.id).collect::<Vec<_>>() {
            project.mark_unsaved(doc);
        }
        Ok(assert_undo(project, history(VIEW), action, snapshot))
    })
}

fn undo(world: &World) {
    world.edit(|project| project.undo(history(VIEW))).unwrap();
}

fn select(world: &World, objects: &[u32]) {
    world.edit(|project| ModelViews::select(project, VIEW, objects, SelectMode::Replace));
}

fn selection(world: &World) -> Vec<u32> {
    world.view(VIEW, |view| view.selection().to_vec())
}

fn revealed(changes: &Changes) -> &[u32] {
    &changes.reveal.as_ref().unwrap().objects
}

fn flver(world: &World, model: DocId) -> Flver2 {
    world.doc(model, |doc| (**doc.flver()).clone())
}

fn path(text: &str) -> FieldPath {
    text.parse().unwrap()
}

/// Parent, first child, previous and next sibling of each bone.
fn links(flver: &Flver2) -> Vec<[i16; 4]> {
    let links = |n: &Node| [n.parent_index, n.first_child_index, n.previous_sibling_index, n.next_sibling_index];
    flver.nodes.iter().map(links).collect()
}

/// Every bone is once in the chain of its parent, or of those without one, and none is under itself.
#[track_caller]
fn assert_linked(flver: &Flver2, what: &str) {
    let nodes = &flver.nodes;
    let get = |index: i16| usize::try_from(index).ok().map(|index| &nodes[index]);
    for parent in -1..nodes.len() as i16 {
        let children: Vec<i16> =
            (0..nodes.len() as i16).filter(|index| get(*index).unwrap().parent_index == parent).collect();
        let is_first = |index: &&i16| get(**index).unwrap().previous_sibling_index == -1;
        let firsts: Vec<i16> = children.iter().filter(is_first).copied().collect();
        assert!(firsts.len() == usize::from(!children.is_empty()), "{firsts:?} are first under {parent}, {what}");
        if let Some(parent) = get(parent) {
            assert_eq!(parent.first_child_index, firsts.first().copied().unwrap_or(-1), "{what}");
        }
        let (mut chain, mut next) = (Vec::new(), firsts.first().copied().unwrap_or(-1));
        while let Some(node) = get(next) {
            assert_eq!(node.previous_sibling_index, chain.last().copied().unwrap_or(-1), "before {next}, {what}");
            chain.push(next);
            next = node.next_sibling_index;
        }
        chain.sort_unstable();
        assert_eq!(chain, children, "under {parent}, {what}");
    }
    for start in nodes {
        let above = std::iter::successors(get(start.parent_index), |node| get(node.parent_index));
        assert!(above.take(nodes.len() + 1).count() <= nodes.len(), "{} is under itself, {what}", start.name);
    }
}

fn close(a: Vector3, b: Vector3) -> bool {
    (a - b).length() < 1e-4
}

#[test]
fn a_new_object_goes_to_the_end_of_its_list() {
    let (world, model) = World::with_model();
    let before = flver(&world, model);

    let material = Material { name: "New".to_owned(), ..Material::default() };
    let add = |object| world.read(|project| AddObject::new(project, model, object)).unwrap();
    let reports = check(&world, add(ModelObject::Material(material.clone())));
    let after = flver(&world, model);
    assert_eq!(after.materials.last(), Some(&material));
    assert_eq!(after.materials[..2], before.materials[..]);
    let id = *world.objects(model, ObjectKind::Material).last().unwrap();
    assert_eq!((revealed(&reports.applied), revealed(&reports.undone)), (&[id][..], &[][..]));
    assert_eq!(selection(&world), [id]);
    assert_eq!(world.last_step(VIEW), "Add New");

    // A bone gets its links and has none of its own
    let node = Node { name: String::new(), parent_index: 1, first_child_index: 5, flags: 1, ..Node::default() };
    check(&world, add(ModelObject::Node(node)));
    let after = flver(&world, model);
    assert_eq!(links(&after)[7], [1, -1, 5, -1]);
    assert_eq!(links(&after)[5], [1, -1, 2, 7]);
    assert_eq!(world.last_step(VIEW), "Add (unnamed)");

    // The bones of a dummy are marked
    let dummy = Dummy { reference_id: 7, parent_bone_index: 4, attach_bone_index: 5, ..Dummy::default() };
    check(&world, add(ModelObject::Dummy(dummy)));
    let after = flver(&world, model);
    assert_eq!([after.nodes[4].flags, after.nodes[5].flags], [4 | 2, 8 | 2]);
    assert_eq!(world.last_step(VIEW), "Add Dummy 7");

    check(&world, add(ModelObject::Mesh(Box::new(before.meshes[0].clone()))));
    assert_eq!(flver(&world, model).meshes[2], before.meshes[0]);
    assert_eq!(world.last_step(VIEW), "Add Mesh 2");

    let skeletons = ModelObject::Skeletons(before.skeletons.unwrap());
    let refused = world.read(|project| AddObject::new(project, model, skeletons).err()).unwrap();
    assert_eq!(refused.code, ErrorCode::Invalid);
}

#[test]
fn copies_go_to_the_end_and_are_selected() {
    let (world, model) = World::with_model();
    let (nodes, meshes) = (world.objects(model, ObjectKind::Node), world.objects(model, ObjectKind::Mesh));
    let materials = world.objects(model, ObjectKind::Material);
    let dummies = world.objects(model, ObjectKind::Dummy);
    let skeletons = world.objects(model, ObjectKind::Skeletons);
    let before = flver(&world, model);

    let chosen = [meshes[1], nodes[2], dummies[0], skeletons[0], materials[1], nodes[2], meshes[0]];
    select(&world, &chosen);
    let duplicate = |objects: &[u32]| world.read(|project| DuplicateObjects::new(project, model, objects)).unwrap();
    let reports = check(&world, duplicate(&chosen).unwrap());
    assert_eq!(world.last_step(VIEW), "Duplicate 5 objects");

    let after = flver(&world, model);
    assert_eq!(after.meshes[2..], [before.meshes[1].clone(), before.meshes[0].clone()]);
    assert_eq!(after.dummies[3], before.dummies[0]);
    assert_eq!(after.materials[2], before.materials[1]);
    // The copy of a bone keeps its parent and flags, but its children stay with the original
    assert_eq!((after.nodes.len(), &*after.nodes[7].name, after.nodes[7].flags), (8, "Spine", 10));
    assert_eq!(links(&after)[7], [1, -1, 5, -1]);
    assert_eq!(links(&after)[5], [1, -1, 2, 7]);
    assert_eq!(after.nodes[2], before.nodes[2]);

    // In the order that they were chosen
    let copies = [
        world.objects(model, ObjectKind::Mesh)[2],
        world.objects(model, ObjectKind::Node)[7],
        world.objects(model, ObjectKind::Dummy)[3],
        world.objects(model, ObjectKind::Material)[2],
        world.objects(model, ObjectKind::Mesh)[3],
    ];
    assert_eq!(revealed(&reports.applied), copies);
    assert_eq!(revealed(&reports.undone), [meshes[1], nodes[2], dummies[0], materials[1], meshes[0]]);
    assert_eq!(selection(&world), copies);
    // A copy is drawn from the mesh that it was copied from
    let source = |mesh: u32| world.doc(model, |doc| doc.mesh_source(mesh));
    assert_eq!([source(copies[0]), source(copies[4])], [Some(1), Some(0)]);

    assert!(duplicate(&skeletons).is_none());

    // Moving a copy leaves the original
    let movement = Matrix4x4::from_translation(Vector3::splat(1.0));
    let moved = world.read(|project| MoveMeshes::new(project, model, &copies[..1], movement)).unwrap();
    check(&world, moved.unwrap());
    let moved = flver(&world, model);
    assert_eq!(moved.meshes[1], before.meshes[1]);
    assert_ne!(moved.meshes[2], before.meshes[1]);
}

#[test]
fn what_is_behind_a_deleted_object_moves_up() {
    let (world, model) = World::with_model();
    let (nodes, meshes) = (world.objects(model, ObjectKind::Node), world.objects(model, ObjectKind::Mesh));
    let (materials, dummies) = (world.objects(model, ObjectKind::Material), world.objects(model, ObjectKind::Dummy));
    let delete = |objects: &[u32]| world.read(|project| DeleteObjects::new(project, model, objects));

    // Mesh 1 uses material 0, and it is behind the other one
    let blocked = delete(&[materials[0]]).err().unwrap();
    assert_eq!(blocked.code, ErrorCode::Refused);
    assert!(blocked.message.contains("Mesh 1"), "{blocked}");
    // Its children, a dummy and a mesh are on it
    assert_eq!(delete(&[nodes[3]]).err().unwrap().code, ErrorCode::Refused);
    assert!(delete(&world.objects(model, ObjectKind::Skeletons)).unwrap().is_none());

    let chosen = [dummies[1], meshes[1], materials[0]];
    select(&world, &[chosen[0], nodes[0], chosen[1]]);
    let reports = check(&world, delete(&chosen).unwrap().unwrap());
    assert_eq!(world.last_step(VIEW), "Delete 3 objects");
    let after = flver(&world, model);
    assert_eq!((after.dummies.len(), after.meshes.len(), after.materials.len()), (2, 1, 1));
    assert_eq!((after.meshes[0].material_index, &*after.materials[0].name), (0, "Skin"));
    assert_eq!((revealed(&reports.applied), revealed(&reports.undone)), (&[][..], &chosen[..]));
    assert!(selection(&world).is_empty());

    // Bone 6 is behind bone 5, which only the skeletons name
    let blocked = delete(&[nodes[5]]).err().unwrap();
    assert_eq!(
        blocked.message,
        world.text("MODEL_Action_Delete_Blocked", &[&"The skeleton set has a bone for node 5 (Tail)"])
    );
    let skeletons = world.objects(model, ObjectKind::Skeletons)[0];
    let other = vec![FieldEdit::set(skeletons, path("AllSkeletons[2].NodeIndex"), 4_i32)];
    check(&world, world.read(|project| EditFields::new(project, model, other)).unwrap().unwrap());
    assert_eq!(world.last_step(VIEW), "Set NodeIndex on SkeletonSet");
    check(&world, delete(&[nodes[5]]).unwrap().unwrap());
    let after = flver(&world, model);
    assert_eq!(
        links(&after),
        [[-1, 1, -1, 5], [0, 2, -1, 4], [1, 3, -1, -1], [2, -1, -1, -1], [0, -1, 1, -1], [-1, -1, 0, -1]]
    );
}

#[test]
fn an_object_moves_with_what_refers_to_it() {
    let (world, model) = World::with_model();
    let before = flver(&world, model);
    let reorder = |object: u32, to: Move| world.read(|project| ReorderObject::new(project, model, object, to)).unwrap();

    for (kind, count) in
        [(ObjectKind::Material, 2), (ObjectKind::Node, 7), (ObjectKind::Dummy, 3), (ObjectKind::Mesh, 2)]
    {
        let ids = world.objects(model, kind);
        assert_eq!(ids.len(), count);
        for (index, id) in ids.iter().enumerate() {
            for to in [Move::Up, Move::Down, Move::Top, Move::Bottom] {
                let new = match to {
                    Move::Up => index.saturating_sub(1),
                    Move::Down => (index + 1).min(count - 1),
                    Move::Top => 0,
                    Move::Bottom => count - 1,
                };
                let Some(action) = reorder(*id, to) else {
                    assert_eq!(new, index, "{kind:?} {index} {to:?}");
                    continue;
                };
                select(&world, &[*id]);
                check(&world, action);
                let mut expected = ids.clone();
                expected.remove(index);
                expected.insert(new, *id);
                assert_eq!(world.objects(model, kind), expected, "{kind:?} {index} {to:?}");
                assert_eq!(selection(&world), [*id]);
                assert_same_model(&before, &flver(&world, model));
                undo(&world);
            }
        }
    }
}

#[test]
fn objects_move_one_after_another_in_one_step() {
    let (world, model) = World::with_model();
    let before = flver(&world, model);
    let nodes = world.objects(model, ObjectKind::Node);
    // Each is made while no other has moved yet
    let bottom = |node: usize| -> Box<dyn Action> {
        let action = world.read(|project| ReorderObject::new(project, model, nodes[node], Move::Bottom));
        Box::new(action.unwrap().unwrap())
    };
    let moves = Compound::new(Description::new("Move two"), vec![bottom(0), bottom(1)]);
    check(&world, moves);
    let expected = [2, 3, 4, 5, 6, 0, 1].map(|node: usize| nodes[node]);
    assert_eq!(world.objects(model, ObjectKind::Node), expected);
    assert_same_model(&before, &flver(&world, model));
    assert_linked(&flver(&world, model), "after both");
}

/// The same bones, meshes and dummies by their names, whatever their indices are.
fn assert_same_model(a: &Flver2, b: &Flver2) {
    let bone = |flver: &Flver2, index: i32| match index {
        -1 => "-".to_owned(),
        index => flver.nodes[index as usize].name.clone(),
    };
    let describe = |flver: &Flver2| {
        let mut all = BTreeSet::new();
        for node in &flver.nodes {
            all.insert(format!("{} under {}", node.name, bone(flver, node.parent_index.into())));
        }
        for dummy in &flver.dummies {
            let [parent, attach] = [dummy.parent_bone_index, dummy.attach_bone_index].map(|b| bone(flver, b.into()));
            all.insert(format!("{} {:?}: {parent} {attach}", dummy.reference_id, dummy.position));
        }
        for mesh in &flver.meshes {
            let bones: Vec<_> = mesh.bone_indices.iter().map(|index| bone(flver, *index)).collect();
            let material = &flver.materials[mesh.material_index as usize].name;
            let at = if mesh.use_bone_weights { String::new() } else { bone(flver, mesh.vertices[0].normal_w) };
            all.insert(format!("{material} {} {bones:?} {at}", bone(flver, mesh.node_index)));
        }
        let skeletons = flver.skeletons.as_ref().unwrap();
        let bones = |list: &[sb_assets::flver::flver2::SkeletonBone]| -> Vec<_> {
            list.iter().map(|b| bone(flver, b.node_index)).collect()
        };
        all.insert(format!("{:?} {:?}", bones(&skeletons.base_skeleton), bones(&skeletons.all_skeletons)));
        all
    };
    assert_eq!(describe(a), describe(b));
}

#[test]
fn fields_are_set_with_what_follows_from_them() {
    let (world, model) = World::with_model();
    let nodes = world.objects(model, ObjectKind::Node);
    let dummies = world.objects(model, ObjectKind::Dummy);
    let materials = world.objects(model, ObjectKind::Material);
    let edit = |edits: Vec<FieldEdit>| world.read(|project| EditFields::new(project, model, edits)).unwrap();

    // Nothing follows from most fields
    let value = Value::from("Leather".to_owned());
    let reports = check(&world, edit(vec![FieldEdit::set_field(materials[0], "Name", value)]).unwrap());
    assert!(matches!(&reports.applied.ids, ChangedIds::These(ids) if *ids == [materials[0]]));
    assert!(reports.applied.reveal.is_none());
    assert_eq!(world.last_step(VIEW), "Set Name on Cloth");
    // It has that value now
    assert!(edit(vec![FieldEdit::set_field(materials[0], "Name", "Leather".to_owned())]).is_none());

    let move_two = vec![
        FieldEdit::set(nodes[1], path("Translation.X"), 5.0_f32),
        FieldEdit::set_field(nodes[2], "Scale", Vector3::splat(3.0)),
    ];
    check(&world, edit(move_two).unwrap());
    let after = flver(&world, model);
    assert_eq!(after.nodes[1].translation, Vector3::new(5.0, 1.0, 0.0));
    assert_eq!(after.nodes[2].scale, Vector3::splat(3.0));
    assert_eq!(world.last_step(VIEW), "Transform 2 objects");

    // The links of the bones follow a new parent
    let reports = check(&world, edit(vec![FieldEdit::set_field(nodes[5], "ParentIndex", 0_i16)]).unwrap());
    assert!(matches!(reports.applied.ids, ChangedIds::All));
    let after = links(&flver(&world, model));
    assert_eq!([after[5], after[2], after[4]], [[0, -1, 4, -1], [1, 3, -1, -1], [0, -1, 1, 5]]);

    // A dummy follows its attach bone when it has one, and its bones are marked
    let attach = vec![
        FieldEdit::set_field(dummies[1], "AttachBoneIndex", 4_i16),
        FieldEdit::set_field(dummies[0], "AttachBoneIndex", -1_i16),
        FieldEdit::set_field(dummies[0], "ParentBoneIndex", 5_i16),
    ];
    check(&world, edit(attach).unwrap());
    let after = flver(&world, model);
    let follows: Vec<_> = after.dummies.iter().map(|dummy| dummy.follow_attach_bone).collect();
    assert_eq!(follows, [false, true, true]);
    assert_eq!([after.nodes[4].flags, after.nodes[5].flags], [4 | 2, 8 | 2]);
    assert_eq!(world.last_step(VIEW), "Set AttachBoneIndex, ParentBoneIndex on 2 objects");
}

#[test]
fn a_bone_cannot_be_under_itself() {
    let (world, model) = World::with_model();
    let nodes = world.objects(model, ObjectKind::Node);
    let before = world.read(snapshot);
    let set = |edits: Vec<(u32, i16)>| {
        let edits = edits.into_iter().map(|(node, parent)| FieldEdit::set_field(node, "ParentIndex", parent)).collect();
        world.read(|project| EditFields::new(project, model, edits)).unwrap().unwrap()
    };
    for parent in [1, 3, 5] {
        let action = Box::new(set(vec![(nodes[1], parent)]));
        let refused = world.try_edit(|project| project.execute(history(VIEW), action));
        let refused = refused.err().unwrap();
        assert_eq!(refused.code, ErrorCode::Refused);
        assert!(refused.message.contains("Pelvis"), "{refused}");
        assert_eq!(world.read(snapshot), before);
        assert!(!world.is_unsaved(model));
    }
    // The other bone still moves
    check(&world, set(vec![(nodes[1], 3), (nodes[6], 4)]));
    let after = links(&flver(&world, model));
    assert_eq!((after[1][0], after[6]), (0, [4, -1, -1, -1]));
}

/// C# checks and links each bone while the others have their new parents already.
#[test]
fn several_bones_get_new_parents_together() {
    let (world, model) = World::with_model();
    let nodes = world.objects(model, ObjectKind::Node);
    let set = |edits: &[(usize, i16)]| {
        let edit = |(node, parent): &(usize, i16)| FieldEdit::set_field(nodes[*node], "ParentIndex", *parent);
        let edits = edits.iter().map(edit).collect();
        world.read(|project| EditFields::new(project, model, edits)).unwrap().unwrap()
    };
    let parents = || flver(&world, model).nodes.iter().map(|node| node.parent_index).collect::<Vec<_>>();

    // Spine can't be under itself. It stays under Pelvis, which so can't go under Spine
    let (before, both) = (world.read(snapshot), Box::new(set(&[(1, 2), (2, 2)])));
    let refused = world.try_edit(|project| project.execute(history(VIEW), both)).err().unwrap();
    assert!(refused.code == ErrorCode::Refused && refused.message.contains("Pelvis"), "{refused}");
    assert_eq!(world.read(snapshot), before);

    // The first one at the top goes under another
    check(&world, set(&[(5, -1), (0, 6)]));
    assert_eq!(parents(), [6, 0, 1, 2, 0, -1, -1]);
    assert_linked(&flver(&world, model), "with a new first one");

    // Two that change places
    check(&world, set(&[(1, 2), (2, 0)]));
    assert_eq!(parents(), [6, 2, 0, 2, 0, -1, -1]);
    assert_linked(&flver(&world, model), "after the change of places");

    // Two that come before the only one at the top
    check(&world, set(&[(5, 6)]));
    check(&world, set(&[(0, -1), (4, -1)]));
    assert_eq!(parents(), [-1, 2, 0, 2, -1, 6, -1]);
    assert_linked(&flver(&world, model), "with two more at the top");
}

#[test]
fn lists_change_through_the_property_grid() {
    let (world, model) = World::with_model();
    let materials = world.objects(model, ObjectKind::Material);
    let meshes = world.objects(model, ObjectKind::Mesh);
    let grid = |objects: &[u32], edit: PropertyEdit| {
        world.read(|project| EditFields::of_grid(project, model, objects, &edit, |_| None))
    };
    let insert = PropertyEdit::insert("Textures", 0);
    // One that is given twice gets one entry
    let twice = [materials[0], materials[1], materials[0]];
    check(&world, grid(&twice, insert).unwrap().unwrap());
    let after = flver(&world, model);
    assert_eq!(after.materials.iter().map(|material| material.textures.len()).collect::<Vec<_>>(), [2, 2]);
    assert_eq!(after.materials[0].textures[1].path, "Cloth_a.tif");
    assert_eq!(world.last_step(VIEW), "Add an entry to Textures on 2 objects");

    let remove = PropertyEdit::Remove { path: "BoneIndices".to_owned(), index: 1 };
    check(&world, grid(&meshes[..1], remove).unwrap().unwrap());
    assert_eq!(flver(&world, model).meshes[0].bone_indices, [1, 3]);
    assert_eq!(world.last_step(VIEW), "Remove an entry from BoneIndices on Mesh 0");

    let set = PropertyEdit::Set { path: "BoneIndices[1]".to_owned(), text: vec![Some("2".to_owned())] };
    check(&world, grid(&meshes[..1], set).unwrap().unwrap());
    assert_eq!(flver(&world, model).meshes[0].bone_indices, [1, 2]);
    assert_eq!(world.last_step(VIEW), "Set BoneIndices on Mesh 0");
}

#[test]
fn geometry_moves_and_is_replaced() {
    let (world, model) = World::with_model();
    let meshes = world.objects(model, ObjectKind::Mesh);
    let nodes = world.objects(model, ObjectKind::Node);
    let before = flver(&world, model);
    let up = Matrix4x4::from_translation(Vector3::new(0.0, 2.0, 0.0));
    let action = world.read(|project| MoveMeshes::new(project, model, &[nodes[0], meshes[0], meshes[0]], up)).unwrap();
    let reports = check(&world, action.unwrap());
    assert_eq!(world.last_step(VIEW), "Transform Mesh 0");
    assert!(matches!(&reports.applied.ids, ChangedIds::These(ids) if *ids == [meshes[0]]));
    let after = flver(&world, model);
    for (new, old) in after.meshes[0].vertices.iter().zip(&before.meshes[0].vertices) {
        assert!(close(new.position, old.position + Vector3::new(0.0, 2.0, 0.0)));
    }
    assert_eq!(after.meshes[1], before.meshes[1]);
    assert!(world.read(|project| MoveMeshes::new(project, model, &nodes, up)).unwrap().is_none());
    assert_eq!(world.last_step(VIEW), "Transform Mesh 0");

    let old = before.meshes[0].clone();
    let geometry = MeshGeometry {
        bone_indices: old.bone_indices,
        vertices: old.vertices,
        face_sets: old.face_sets,
        vertex_buffers: old.vertex_buffers,
        bounding_box: old.bounding_box,
    };
    let action = world.read(|project| ReplaceGeometry::new(project, model, meshes[0], geometry)).unwrap();
    check(&world, action);
    assert_eq!(flver(&world, model).meshes[0].vertices, before.meshes[0].vertices);
}

fn world_position(flver: &Flver2, node: usize) -> Vector3 {
    bone_world_matrices(&flver.nodes)[node].translation()
}

fn dummy_position(flver: &Flver2, dummy: usize) -> Vector3 {
    let dummy = &flver.dummies[dummy];
    dummy.position.transform(&bone_world_matrices(&flver.nodes)[dummy.parent_bone_index as usize])
}

#[test]
fn a_new_parent_leaves_objects_where_they_are() {
    let (world, model) = World::with_model();
    let nodes = world.objects(model, ObjectKind::Node);
    let dummies = world.objects(model, ObjectKind::Dummy);
    let before = flver(&world, model);
    let under = |object: u32, bone: Option<u32>| world.read(|project| reparent(project, model, object, bone));

    check(&world, under(nodes[3], Some(nodes[5])).unwrap().unwrap());
    let after = flver(&world, model);
    assert_eq!(after.nodes[3].parent_index, 5);
    assert!(close(world_position(&after, 3), world_position(&before, 3)));
    // The bone it is under now is twice as large
    assert!(close(after.nodes[3].scale, Vector3::splat(0.5)));
    assert_eq!(world.last_step(VIEW), "Move Hand under Tail");

    check(&world, under(nodes[3], None).unwrap().unwrap());
    assert!(close(world_position(&flver(&world, model), 3), world_position(&before, 3)));
    assert_eq!(world.last_step(VIEW), "Move Hand under the top level");
    assert!(under(nodes[3], None).unwrap().is_none());

    check(&world, under(dummies[0], Some(nodes[2])).unwrap().unwrap());
    let after = flver(&world, model);
    assert_eq!((after.dummies[0].parent_bone_index, after.dummies[0].attach_bone_index), (2, 3));
    assert!(close(dummy_position(&after, 0), dummy_position(&before, 0)));
    assert_eq!(world.last_step(VIEW), "Move Dummy 100 under Spine");

    let refused = under(nodes[1], Some(nodes[2])).err().unwrap();
    assert_eq!(refused.code, ErrorCode::Refused);
    assert_eq!(refused.message, world.text("MODEL_Contents_Drop_Into_Own_Child", &[&"Pelvis", &"Spine"]));
    assert_eq!(under(nodes[1], Some(dummies[0])).err().unwrap().code, ErrorCode::Invalid);
    assert!(under(world.objects(model, ObjectKind::Mesh)[0], Some(nodes[1])).unwrap().is_none());

    let action = world.read(|project| attach(project, model, dummies[1], Some(nodes[3]))).unwrap();
    check(&world, action.unwrap());
    let after = flver(&world, model);
    assert_eq!((after.dummies[1].attach_bone_index, after.dummies[1].follow_attach_bone), (3, true));
    assert_eq!(after.dummies[1].position, before.dummies[1].position);

    // Unless the same edits say otherwise
    let edits = vec![
        FieldEdit::set_field(dummies[1], "FollowAttachBone", false),
        FieldEdit::set_field(dummies[1], "AttachBoneIndex", 2i16),
    ];
    check(&world, world.read(|project| EditFields::new(project, model, edits)).unwrap().unwrap());
    let after = flver(&world, model);
    assert_eq!((after.dummies[1].attach_bone_index, after.dummies[1].follow_attach_bone), (2, false));
}

#[test]
fn a_drag_moves_everything_that_is_selected_once() {
    let (world, model) = World::with_model();
    let nodes = world.objects(model, ObjectKind::Node);
    let dummies = world.objects(model, ObjectKind::Dummy);
    let meshes = world.objects(model, ObjectKind::Mesh);
    let materials = world.objects(model, ObjectKind::Material);
    let before = flver(&world, model);

    // Spine is under Pelvis, and dummy 2 under Spine
    let chosen = [materials[0], nodes[2], dummies[2], nodes[1], meshes[1], dummies[1], nodes[1]];
    assert_eq!(world.doc(model, |doc| movable(doc, &chosen)), [nodes[1], meshes[1], dummies[1]]);

    let from = world.read(|project| gizmo_pose(project, model, nodes[1])).unwrap().unwrap();
    assert!(close(from.position, world_position(&before, 1)));
    let by = Vector3::new(1.0, 2.0, -3.0);
    let to = Pose { position: from.position + by, ..from };
    let drag = |chosen: &[u32], from: &Pose, to: &Pose, with_scale: bool| {
        world.read(|project| transform(project, model, chosen, from, to, with_scale)).unwrap()
    };
    check_boxed(&world, drag(&chosen, &from, &to, false).unwrap());
    assert_eq!(world.last_step(VIEW), "Transform 3 objects");
    let after = flver(&world, model);
    for node in [1, 2, 3, 5] {
        assert!(close(world_position(&after, node), world_position(&before, node) + by), "{node}");
    }
    assert!(close(dummy_position(&after, 1), dummy_position(&before, 1) + by));
    assert!(close(dummy_position(&after, 2), dummy_position(&before, 2) + by));
    assert_eq!(after.meshes[0], before.meshes[0]);
    assert!(drag(&chosen, &from, &from, false).is_none());
    assert!(drag(&materials, &from, &to, false).is_none());
    assert!(world.read(|project| gizmo_pose(project, model, materials[0])).unwrap().is_none());

    // The model is turned in the viewport only
    let turned = Quaternion::from_axis_angle(Vector3::UNIT_Y, std::f32::consts::FRAC_PI_2);
    world.edit(|project| {
        project.parts.get_mut::<ModelBank>()?.open_mut(model)?.display_rotation = turned;
        Ok(())
    });
    let point = Vector3::new(4.0, 5.0, 6.0);
    let action = world.read(|project| pull_to(project, model, &[dummies[0], nodes[6]], point)).unwrap().unwrap();
    check_boxed(&world, action);
    let pose = |object: u32| world.read(|project| gizmo_pose(project, model, object)).unwrap().unwrap().position;
    assert!(close((pose(dummies[0]) + pose(nodes[6])) / 2.0, point));
    assert!(world.read(|project| pull_to(project, model, &materials, point)).unwrap().is_none());
}

#[test]
fn adding_a_dummy_without_a_viewport_falls_back_to_the_model_origin() {
    let (world, model) = World::with_model();
    let previous = world.objects(model, ObjectKind::Dummy);
    world.call::<serde_json::Value>("model/object/add-dummy", json!({"view": VIEW, "point": null})).unwrap();
    let saved = flver(&world, model);
    assert_eq!(saved.dummies.len(), previous.len() + 1);
    assert!(close(dummy_position(&saved, previous.len()), Vector3::ZERO));
    undo(&world);
    assert_eq!(world.objects(model, ObjectKind::Dummy), previous);
}

#[test]
fn new_objects_are_as_those_of_the_games() {
    let (world, model) = World::with_model();
    let nodes = world.objects(model, ObjectKind::Node);
    let dummies = world.objects(model, ObjectKind::Dummy);
    let materials = world.objects(model, ObjectKind::Material);
    let point = Vector3::new(1.0, 1.0, 1.0);
    let dummy = |selected: &[u32]| {
        check(&world, world.read(|project| new_dummy(project, model, selected, point)).unwrap());
        let added = flver(&world, model).dummies.pop().unwrap();
        undo(&world);
        added
    };
    // At the place and in the group of the selected dummy
    let new = dummy(&[dummies[2]]);
    assert_eq!((new.parent_bone_index, new.attach_bone_index, new.reference_id), (2, 2, 102));
    assert!(close(new.position, Vector3::new(0.25, 0.0, 0.0)));
    assert_eq!((new.unk30, new.unk34, new.follow_attach_bone, new.use_upward_vector), (103, 7, true, true));
    // On the selected bone, in the group of the dummies that are there, or of most
    let new = dummy(&[nodes[3]]);
    assert_eq!((new.parent_bone_index, new.attach_bone_index, new.unk30), (0, 3, 104));
    assert!(close(new.position, world_position(&flver(&world, model), 3)));
    assert_eq!(dummy(&[nodes[5]]).parent_bone_index, 0);
    // At the point
    let new = dummy(&[]);
    assert_eq!((new.parent_bone_index, new.attach_bone_index, new.follow_attach_bone), (0, -1, false));
    assert!(close(new.position, point));

    let bone = |selected: &[u32]| {
        check(&world, world.read(|project| new_bone(project, model, selected)).unwrap());
        flver(&world, model).nodes.pop().unwrap()
    };
    let new = bone(&[nodes[2]]);
    assert_eq!((&*new.name, new.parent_index, new.flags), ("NewBone", 2, Node::DISABLED));
    let new = bone(&[nodes[2], nodes[3]]);
    assert_eq!((&*new.name, new.parent_index), ("NewBone_1", -1));

    let material = |selected: &[u32]| {
        check(&world, world.read(|project| new_material(project, model, selected)).unwrap());
        flver(&world, model).materials.pop().unwrap()
    };
    let new = material(&[materials[1]]);
    assert_eq!((&*new.name, &*new.mtd, new.textures.len()), ("Skin_1", "N:\\Skin.mtd", 1));
    assert_eq!(material(&[]).name, "Cloth_1");
    assert_eq!(material(&[]).name, "Cloth_2");
}

#[test]
fn references_are_picked_by_name() {
    let (world, model) = World::with_model();
    let nodes = world.objects(model, ObjectKind::Node);
    let meshes = world.objects(model, ObjectKind::Mesh);
    let words = world.host.shared.get::<Localization>();
    world.doc(model, |doc| {
        let field = |object: u32, name: &str| reference_field(doc.object(object).unwrap(), name);
        let parent = field(nodes[1], "ParentIndex").unwrap();
        assert_eq!((parent.to, parent.has_none, parent.is_read_only), (ObjectKind::Node, true, false));
        assert!(field(nodes[1], "NextSiblingIndex").unwrap().is_read_only);
        assert!(field(nodes[1], "Flags").is_none());
        let choices = reference_choices(&words, doc, nodes[1], parent);
        let blocked: Vec<_> = choices.iter().filter(|choice| choice.is_blocked).map(|choice| choice.index).collect();
        assert_eq!((choices[0].index, &*choices[4].label, choices.len()), (-1, "3: Hand", 8));
        assert_eq!(blocked, [1, 2, 3, 5]);

        let material = field(meshes[0], "MaterialIndex").unwrap();
        let choices = reference_choices(&words, doc, meshes[0], material);
        assert_eq!(choices.iter().map(|choice| &*choice.label).collect::<Vec<_>>(), ["0: Cloth", "1: Skin"]);
        let missing = reference_label(&words, doc.flver(), ObjectKind::Material, 9);
        assert_eq!(missing, format!("9: {}", words.get("MODEL_Properties_Reference_Missing")));
    });
}

#[test]
fn model_view_reports_frame_and_pull_for_the_model_and_objects() {
    let (world, model) = World::with_model();
    let flags = || {
        let state = world.call::<serde_json::Value>("model/view/state", json!({"view": VIEW})).unwrap();
        (state["rootSelected"].as_bool().unwrap(), state["canPull"].as_bool().unwrap())
    };
    let root = |mode| {
        world.click("model/contents", json!({"view": VIEW}), json!({"kind": "One", "id": model.0}), mode).unwrap();
    };
    assert_eq!(flags(), (false, false));
    world.events();
    root("Replace");
    assert_eq!(flags(), (true, false));
    assert!(world.events().iter().any(|event| matches!(event, Event::ViewChanged(_))));
    let rows = world.rows("model/contents", json!({"view": VIEW}));
    assert!(rows[0].selected && rows[0].active);
    root("Toggle");
    assert_eq!(flags(), (false, false));
    root("Replace");
    select(&world, &[]);
    assert_eq!(flags(), (false, false));
    let material = world.objects(model, ObjectKind::Material)[0];
    select(&world, &[material]);
    assert_eq!(flags(), (false, false));
    for kind in [ObjectKind::Node, ObjectKind::Dummy, ObjectKind::Mesh] {
        select(&world, &[material, world.objects(model, kind)[0]]);
        assert_eq!(flags(), (false, true));
    }
}

#[test]
fn commands_edit_what_is_selected() {
    let world = World::characters();
    let view: u32 = world.call("model/view/open", json!(null)).unwrap();
    let file = world.file("c1000");
    let names: Vec<String> = world.task("model/models", json!({ "file": file })).unwrap();
    assert_eq!(names, ["c1000"]);
    let nothing = world.call::<serde_json::Value>("model/object/delete", json!({ "view": view, "objects": null }));
    assert_eq!(nothing.err().unwrap().code, ErrorCode::NotFound);

    let load = json!({ "view": view, "file": file, "name": "c1000" });
    let model: DocId = world.task("model/view/load", load).unwrap();
    let nodes = world.objects(model, ObjectKind::Node);
    let dummies = world.objects(model, ObjectKind::Dummy);
    let run = |name: &str, args: serde_json::Value| world.call::<serde_json::Value>(name, args);
    let state = || run("model/view/state", json!({ "view": view })).unwrap();

    let refused = run("model/object/duplicate", json!({ "view": view, "objects": null })).err().unwrap();
    assert_eq!(
        (refused.code, refused.message),
        (ErrorCode::Refused, world.text("MODEL_Tools_Log_No_Object_Selected", &[]))
    );
    let skeletons = world.objects(model, ObjectKind::Skeletons);
    let refused = run("model/object/duplicate", json!({ "view": view, "objects": skeletons })).err().unwrap();
    assert_eq!(refused.code, ErrorCode::Refused);

    let select = json!({ "view": view, "objects": [dummies[0], 123_456, dummies[1]], "mode": "Replace" });
    run("model/view/select", select).unwrap();
    assert_eq!(state()["selection"], json!([dummies[0], dummies[1]]));
    assert_eq!(state()["selectedName"], json!(null));
    run("model/object/duplicate", json!({ "view": view, "objects": null })).unwrap();
    let copies = world.objects(model, ObjectKind::Dummy)[3..].to_vec();
    assert_eq!(state()["selection"], json!(copies));
    run("model/object/delete", json!({ "view": view, "objects": null })).unwrap();
    assert_eq!(state()["selection"], json!([]));

    // Others than those that are selected
    run("model/object/move", json!({ "view": view, "objects": [dummies[2]], "to": "top" })).unwrap();
    assert_eq!(world.objects(model, ObjectKind::Dummy), [dummies[2], dummies[0], dummies[1]]);
    let two = run("model/object/move", json!({ "view": view, "objects": dummies, "to": "top" })).err().unwrap();
    assert_eq!(two.message, world.text("MODEL_Action_Order_Map_Object_Error", &[]));
    assert!(run("model/object/move", json!({ "view": view, "objects": [dummies[2]], "to": "up" })).unwrap().is_null());
    // The skeletons are in no list, so they don't count
    let with_skeletons = json!({ "view": view, "objects": [skeletons[0], dummies[2]], "to": "up" });
    assert!(run("model/object/move", with_skeletons).unwrap().is_null());
    let refused = run("model/object/move", json!({ "view": view, "objects": skeletons, "to": "up" })).err().unwrap();
    assert_eq!(refused.message, world.text("MODEL_Tools_Log_No_Object_Selected", &[]));

    run("model/object/add-dummy", json!({ "view": view, "point": [1.0, 2.0, 3.0] })).unwrap();
    run("model/object/add-bone", json!({ "view": view })).unwrap();
    assert_eq!(state()["selectedName"], json!("NewBone"));
    run("model/object/add-material", json!({ "view": view })).unwrap();
    run("model/object/reparent", json!({ "view": view, "object": nodes[6], "bone": nodes[1] })).unwrap();
    run("model/object/attach", json!({ "view": view, "object": dummies[1], "bone": null })).unwrap();
    let pull = json!({ "view": view, "objects": [nodes[6]], "point": [0.0, 9.0, 0.0] });
    run("model/object/pull", pull.clone()).unwrap();
    // It is there now
    assert!(run("model/object/pull", pull).unwrap().is_null());
    let refused = run("model/object/pull", json!({ "view": view, "objects": skeletons, "point": [0.0, 9.0, 0.0] }));
    assert_eq!(refused.err().unwrap().message, world.text("MODEL_Tools_Log_No_Object_Selected", &[]));
    assert!(close(world_position(&flver(&world, model), 6), Vector3::new(0.0, 9.0, 0.0)));

    let shown = &state()["model"];
    assert_eq!((&shown["name"], &shown["unsaved"]), (&json!("c1000"), &json!(true)));
    let views = run("model/views", json!(null)).unwrap();
    let other = json!({ "view": 0, "active": false, "shown": null });
    assert_eq!(views, json!([other, { "view": view, "active": true, "shown": "c1000" }]));
    for _ in 0..8 {
        world.edit(|project| project.undo(history(view))).unwrap();
    }
    let steps: serde_json::Value = world.call("edit/steps", json!({ "editor": "model", "view": view })).unwrap();
    assert_eq!(steps["undo"], json!([]));
    // As in C#: only a save makes it clean
    assert!(world.is_unsaved(model));
}

/// The objects that each object names, and no index.
fn references(doc: &ModelDoc) -> BTreeMap<u32, Vec<Option<u32>>> {
    let flver = doc.flver();
    let id = |kind: ObjectKind, index: i32| Some(doc.objects(kind)[usize::try_from(index).ok()?]);
    let bone = |index: i32| id(ObjectKind::Node, index);
    let mut all = BTreeMap::new();
    let nodes = doc.objects(ObjectKind::Node).iter().zip(&flver.nodes);
    all.extend(nodes.map(|(object, node)| (*object, vec![bone(node.parent_index.into())])));
    let of_dummy = |dummy: &Dummy| vec![bone(dummy.parent_bone_index.into()), bone(dummy.attach_bone_index.into())];
    let dummies = doc.objects(ObjectKind::Dummy).iter().zip(&flver.dummies);
    all.extend(dummies.map(|(object, dummy)| (*object, of_dummy(dummy))));
    for (object, mesh) in doc.objects(ObjectKind::Mesh).iter().zip(&flver.meshes) {
        let mut named = vec![id(ObjectKind::Material, mesh.material_index), bone(mesh.node_index)];
        named.extend(mesh.bone_indices.iter().map(|index| bone(*index)));
        for vertex in &mesh.vertices {
            if mesh.use_bone_weights {
                let weights = vertex.bone_weights.iter().zip(vertex.bone_indices);
                named.extend(weights.filter(|(weight, _)| **weight != 0.0).map(|(_, index)| bone(index)));
            } else {
                named.push(bone(vertex.normal_w));
            }
        }
        all.insert(*object, named);
    }
    let skeletons = flver.skeletons.as_ref().unwrap();
    let bones = skeletons.base_skeleton.iter().chain(&skeletons.all_skeletons).map(|b| bone(b.node_index));
    all.insert(doc.objects(ObjectKind::Skeletons)[0], bones.collect());
    all
}

/// An xorshift, so that a failure comes again.
struct Random(u64);

impl Random {
    fn below(&mut self, count: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % count
    }

    fn some(&mut self, of: &[u32]) -> Vec<u32> {
        (0..=self.below(4)).map(|_| of[self.below(of.len())]).collect()
    }
}

/// Edits that build on each other: every bone stays linked, adding, removing and moving objects changes no reference of the
/// others, and all of it is undone and redone.
#[test]
fn edits_in_any_order_keep_the_model_whole() {
    let mut done = BTreeMap::new();
    for seed in 1..=30 {
        let (world, model) = World::with_model();
        let mut random = Random(seed * 0x9E37_79B9);
        let mut steps = vec![world.read(snapshot)];
        for _ in 0..25 {
            let all: Vec<u32> = world.doc(model, |doc| doc.all_objects().collect());
            let nodes = world.objects(model, ObjectKind::Node);
            let (chosen, node) = (random.some(&all), random.some(&nodes)[0]);
            let bone = (random.below(4) > 0).then_some(node);
            let to = [Move::Up, Move::Down, Move::Top, Move::Bottom][random.below(4)];
            let mut parents = Vec::new();
            for node in random.some(&nodes) {
                parents.push((node, random.below(nodes.len() + 1) as i16 - 1));
            }
            let kind = random.below(9);
            let make = |project: &Project| -> Result<Option<Box<dyn Action>>> {
                fn boxed(action: impl Action + 'static) -> Box<dyn Action> {
                    Box::new(action)
                }
                Ok(match kind {
                    0 => Some(boxed(new_bone(project, model, &chosen)?)),
                    1 => Some(boxed(new_dummy(project, model, &chosen, Vector3::ONE)?)),
                    2 => DuplicateObjects::new(project, model, &chosen)?.map(boxed),
                    3 | 4 => DeleteObjects::new(project, model, &chosen)?.map(boxed),
                    5 => ReorderObject::new(project, model, chosen[0], to)?.map(boxed),
                    6 => {
                        let edit = |(node, parent)| FieldEdit::set_field(node, "ParentIndex", parent);
                        EditFields::new(project, model, parents.iter().copied().map(edit).collect())?.map(boxed)
                    }
                    7 => reparent(project, model, chosen[0], bone)?.map(boxed),
                    _ => attach(project, model, chosen[0], bone)?.map(boxed),
                })
            };
            // Some are refused, or aren't for such an object
            let Ok(Some(action)) = world.read(make) else { continue };
            let what = format!("seed {seed}, step {}: {}", steps.len(), action.describe().name);
            let before = world.doc(model, references);
            if world.try_edit(|project| project.execute(history(VIEW), action)).is_err() {
                assert_eq!(world.read(snapshot), steps[steps.len() - 1], "{what}");
                continue;
            }
            *done.entry(kind).or_insert(0) += 1;
            assert_linked(&flver(&world, model), &what);
            if kind < 6 {
                let after = world.doc(model, references);
                let stayed = before.iter().filter(|(object, _)| after.contains_key(object));
                stayed.for_each(|(object, named)| assert_eq!(after[object], *named, "{what}"));
            }
            steps.push(world.read(snapshot));
        }
        for step in steps.iter().rev().skip(1) {
            undo(&world);
            assert_eq!(world.read(snapshot), *step, "seed {seed}");
        }
        for step in &steps[1..] {
            world.edit(|project| project.redo(history(VIEW)));
            assert_eq!(world.read(snapshot), *step, "seed {seed}");
        }
    }
    assert!(done.len() == 9 && done.values().all(|count| *count > 10), "{done:?}");
}
