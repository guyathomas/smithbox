//! Removing, duplicating, replacing and adding navmesh models.
//!
//! What refers to a navmesh entry:
//!
//! - By NameID: NVA and NVC connectors, and the faces of node banks (n set only).
//! - By position in the NVA's list: gates, whose partner there points back.
//! - The NameID of most games has the n entry's position in it, so inserting or deleting entries would change it too.
//!
//! The game's files have many placeholder entries, without faces and gates and with an empty or missing file, in pairs across
//! the two sets. So a removed model becomes a placeholder and a duplicate fills a free pair, and no NameID or position
//! changes. Only [`add`] makes new entries.

use std::collections::BTreeSet;
use std::sync::Arc;

use sb_havok::{HavokDocument, HavokSdk, ObjectId};
use sb_hkgeom::nav::{self, DirectedGraph, FaceTree, NavMesh};
use sb_io::{Error, Result, Vector3, Vector4};
use sb_nav::nva::{Connector, GateNode, Navmesh, NodeBank, Section};
use sb_nav::Nva;

use super::map::{entries_mut, NavigationMap};
use super::profile::NameIdKind;
use super::{
    distinct, mesh_name, quarter_of, set_of, tree, EditError, EditResult, FileChange, NavGameProfile, NavmeshModel,
    NavmeshSet, RemapResult,
};

/// What a model edit did.
#[derive(Debug, Clone, Default)]
pub struct ModelEdit {
    /// The files to replace. The map still has the old ones.
    pub files: Vec<FileChange>,
    /// What changed in the NVA and the NVC files.
    pub changes: RemapResult,
    /// The positions of the n and o entries that [`add`] made. Entries after the first have moved.
    pub added: Option<(usize, Option<usize>)>,
}

impl ModelEdit {
    fn new() -> Self {
        Self { changes: RemapResult { is_nva_changed: true, ..RemapResult::default() }, ..Self::default() }
    }
}

/// The connectors of a map's NVA and NVC files as they were, so that an edit can be undone exactly.
#[derive(Debug, Clone)]
pub struct ConnectionState {
    nva: Option<Section<Connector>>,
    /// By the names of the files.
    nvcs: Vec<(String, Vec<Connector>)>,
}

impl ConnectionState {
    pub fn new(map: &NavigationMap) -> Self {
        let nvcs = map.nvcs.iter().map(|file| (file.name.clone(), file.nvc.connectors.clone())).collect();
        Self { nva: map.nva.connectors.clone(), nvcs }
    }

    pub fn restore(&self, map: &mut NavigationMap) {
        map.nva.connectors.clone_from(&self.nva);
        for (name, connectors) in &self.nvcs {
            if let Some(file) = map.nvcs.iter_mut().find(|file| file.name == *name) {
                file.nvc.connectors.clone_from(connectors);
            }
        }
    }
}

/// The parts of a map's NVA and NVC files that a model edit changes, as they were.
#[derive(Debug, Clone)]
pub struct ModelState {
    navmeshes: Option<Section<Navmesh>>,
    node_banks: Option<Section<NodeBank>>,
    connections: ConnectionState,
}

impl ModelState {
    pub fn new(map: &NavigationMap) -> Self {
        Self {
            navmeshes: map.nva.navmeshes.clone(),
            node_banks: map.nva.node_banks.clone(),
            connections: ConnectionState::new(map),
        }
    }

    pub fn restore(&self, map: &mut NavigationMap) {
        map.nva.navmeshes.clone_from(&self.navmeshes);
        map.nva.node_banks.clone_from(&self.node_banks);
        self.connections.restore(map);
    }
}

/// Whether a model has an entry in every set the game has.
fn has_every_entry(map: &NavigationMap, model: &NavmeshModel) -> bool {
    model.o_entry.is_some() || !map.profile.has_o_set
}

/// A model's entries in the sets the game has.
fn entries_of(map: &NavigationMap, model: &NavmeshModel) -> Vec<usize> {
    map.profile.sets().iter().filter_map(|&set| model.entry(set)).collect()
}

/// Models that can be removed: with faces, not split into quarters, and with files no other entry uses.
pub fn removable(map: &NavigationMap) -> Vec<NavmeshModel> {
    let mut models = map.models();
    models.retain(|model| {
        !map.is_placeholder(model)
            && model.quarters.is_empty()
            && has_every_entry(map, model)
            && !shares_files(map, model)
    });
    models
}

/// Placeholders a duplicate can fill: without faces, quarters and gates, with an entry in each set, and with file names no
/// other entry uses (some maps list a ModelID twice, e.g. 443590 in m60_44_35_00).
pub fn free_slots(map: &NavigationMap) -> Vec<NavmeshModel> {
    let mut models = map.models();
    models.retain(|model| {
        map.is_placeholder(model)
            && has_every_entry(map, model)
            && entries_of(map, model).iter().all(|&entry| map.navmeshes()[entry].gate_nodes.is_empty())
            && !shares_files(map, model)
    });
    models
}

/// Whether another entry of the map names one of a model's files.
fn shares_files(map: &NavigationMap, model: &NavmeshModel) -> bool {
    let own = entries_of(map, model);
    let names: Vec<_> = own.iter().map(|&entry| map.file_name_of(&map.navmeshes()[entry])).collect();
    let mut others = map.navmeshes().iter().enumerate().filter(|(i, _)| !own.contains(i));
    others.any(|(_, entry)| names.contains(&map.file_name_of(entry)))
}

/// Sets every entry's `face_data_index` to the total of the face counts before it, as the game's files have it. Left as it
/// is in a game where it is something else (DB_NT).
pub fn recompute_face_data_index(nva: &mut Nva, profile: &NavGameProfile) {
    if !profile.face_data_index_is_running_total {
        return;
    }
    let mut total = 0i32;
    for entry in entries_mut(&mut nva.navmeshes) {
        entry.face_data_index = total;
        total = total.wrapping_add(entry.face_count);
    }
}

/// Drops every connection and node bank face that names one of these navmeshes, in the NVC files on this map's side.
fn disconnect(map: &mut NavigationMap, entries: &[usize], changes: &mut RemapResult) {
    let names: Vec<_> = entries.iter().map(|&entry| map.navmeshes()[entry].name_id).collect();
    if let Some(section) = &mut map.nva.connectors {
        section.entries.retain(|c| !names.contains(&c.main_name_id) && !names.contains(&c.target_name_id));
    }
    for (i, file) in map.nvcs.iter_mut().enumerate() {
        let (is_a, is_b) = (file.map_a() == map.map_id, file.map_b() == map.map_id);
        let connectors = &mut file.nvc.connectors;
        let before = connectors.len();
        connectors
            .retain(|c| !(is_a && names.contains(&c.main_name_id)) && !(is_b && names.contains(&c.target_name_id)));
        if connectors.len() < before {
            changes.nvcs_changed.insert(i);
        }
    }
    for bank in entries_mut(&mut map.nva.node_banks) {
        bank.faces.retain(|face| !names.contains(&face.collision_id));
    }
}

/// Turns a model into a placeholder like the game's own: its entries get no faces and `unk4c` 1, and lose their gates, as do
/// the gates of other navmeshes that lead to them. Every connection naming either entry is dropped, with the node bank faces
/// of its n entry. Its files become empty navmesh files.
pub fn remove(map: &mut NavigationMap, model: &NavmeshModel) -> EditResult<ModelEdit> {
    if !model.quarters.is_empty() || !has_every_entry(map, model) {
        return Err(EditError::Refused("MAP_Navigation_Model_Error_Quarters"));
    }
    if map.is_placeholder(model) {
        return Err(EditError::Refused("MAP_Navigation_Model_Error_Placeholder"));
    }
    let entries = entries_of(map, model);
    let mut edit = ModelEdit::new();
    for &entry in &entries {
        if let Some(file) = map.file_of(&map.navmeshes()[entry]) {
            let after = Some(Arc::new(empty_copy(&file.document)?));
            edit.files.push(FileChange { name: file.name.clone(), before: Some(file.document.clone()), after });
        }
    }

    let profile = map.profile;
    remove_gates_to(map.navmeshes_mut(), &entries.iter().copied().collect(), profile);
    disconnect(map, &entries, &mut edit.changes);
    for &entry in &entries {
        let entry = &mut map.navmeshes_mut()[entry];
        entry.face_count = 0;
        entry.unk4c = 1;
    }
    recompute_face_data_index(&mut map.nva, profile);
    Ok(edit)
}

/// Copies a model into a free placeholder pair, moved by an offset: the slot's files become copies of the source's, and its
/// entries get their face counts and placement. The slot keeps its ModelID and NameIDs. The copy has no connections or gates;
/// stitching joins it to its neighbours.
pub fn duplicate(
    map: &mut NavigationMap,
    source: &NavmeshModel,
    slot: &NavmeshModel,
    offset: Vector3,
) -> EditResult<ModelEdit> {
    let source_files: Option<Vec<_>> = (map.profile.sets().iter())
        .map(|&set| {
            let entry = &map.navmeshes()[source.entry(set)?];
            Some((set, entry.clone(), map.file_of(entry)?.document.clone()))
        })
        .collect();
    let Some(source_files) = source_files.filter(|_| source.quarters.is_empty()) else {
        return Err(EditError::Refused("MAP_Navigation_Model_Error_Source"));
    };
    if !free_slots(map).contains(slot) {
        return Err(EditError::Refused("MAP_Navigation_Model_Error_Slot"));
    }

    let mut edit = ModelEdit::new();
    let mut face_counts = Vec::new();
    for (set, _, document) in &source_files {
        let copy = Arc::new(translated_copy(document, offset)?);
        face_counts.push(face_count(&copy)?);
        edit.files.push(file_change(map, mesh_name(&map.name_base, *set, slot.model_id), copy));
    }
    for ((set, source, _), face_count) in source_files.iter().zip(face_counts) {
        if let Some(entry) = slot.entry(*set) {
            let entry = &mut map.navmeshes_mut()[entry];
            entry.face_count = face_count;
            entry.unk4c = 0;
            // The copy's vertices are in the source's space, so the slot is placed as the source is
            place_as(entry, source);
        }
    }
    recompute_face_data_index(&mut map.nva, map.profile);
    Ok(edit)
}

fn face_count(document: &HavokDocument) -> Result<i32> {
    let mesh = NavMesh::read(&document.objects, tree::first_mesh(&document.objects)?)?;
    Ok(mesh.faces.len() as i32)
}

fn file_change(map: &NavigationMap, name: String, after: Arc<HavokDocument>) -> FileChange {
    let before = map.files.get(&name).map(|file| file.document.clone());
    FileChange { name, before, after: Some(after) }
}

fn place_as(entry: &mut Navmesh, source: &Navmesh) {
    (entry.position, entry.position_w) = (source.position, source.position_w);
    (entry.rotation, entry.rotation_w) = (source.rotation, source.rotation_w);
    (entry.scale, entry.scale_w) = (source.scale, source.scale_w);
}

/// The documents of an edit with the sets they go in; the o one only in a game with an o set.
fn documents_by_set(
    map: &NavigationMap,
    n: &Arc<HavokDocument>,
    o: Option<&Arc<HavokDocument>>,
) -> EditResult<Vec<(NavmeshSet, Arc<HavokDocument>, i32)>> {
    let mut documents = vec![(NavmeshSet::N, n)];
    if map.profile.has_o_set {
        documents.push((NavmeshSet::O, o.ok_or(EditError::Refused("MAP_Navigation_Generate_Error_File"))?));
    }
    documents.into_iter().map(|(set, document)| Ok((set, document.clone(), face_count(document)?))).collect()
}

/// Puts generated n and o files in a model. It is either
///
/// - a free placeholder pair, as for [`duplicate`]. With a ModelID, the pair takes it (the collision model's, as the game's
///   models have), if no other entry has it. NameIDs don't change. Or
/// - a model with faces, whose navmesh is replaced: its connections and node bank faces name faces and edges of the old
///   mesh, so they are dropped. Its gates are kept: they name navmeshes, not faces.
pub fn generate(
    map: &mut NavigationMap,
    target: &NavmeshModel,
    n: &Arc<HavokDocument>,
    o: Option<&Arc<HavokDocument>>,
    model_id: Option<i32>,
) -> EditResult<ModelEdit> {
    let documents = documents_by_set(map, n, o)?;
    let is_slot = free_slots(map).contains(target);
    if !is_slot && !removable(map).contains(target) {
        return Err(EditError::Refused("MAP_Navigation_Model_Error_Slot"));
    }
    let entries = entries_of(map, target);
    let mut edit = ModelEdit::new();

    if let Some(id) = model_id.filter(|&id| is_slot && id != target.model_id) {
        let own = [Some(target.n_entry), target.o_entry];
        if (map.navmeshes().iter().enumerate()).any(|(i, entry)| entry.model_id == id && !own.contains(&Some(i))) {
            return Err(EditError::Refused("MAP_Navigation_Generate_Error_Model_Id"));
        }
        // The files the placeholder had go: the pair is named after its new ModelID
        for &set in map.profile.sets() {
            if let Some(file) = map.files.get(&mesh_name(&map.name_base, set, target.model_id)) {
                let before = Some(file.document.clone());
                edit.files.push(FileChange { name: file.name.clone(), before, after: None });
            }
        }
        for &entry in &entries {
            map.navmeshes_mut()[entry].model_id = id;
        }
    }
    if !is_slot {
        disconnect(map, &entries, &mut edit.changes);
    }

    for (set, document, face_count) in documents {
        let Some(entry) = target.entry(set) else { continue };
        let name = mesh_name(&map.name_base, set, map.navmeshes()[entry].model_id);
        edit.files.push(file_change(map, name, document));
        let entry = &mut map.navmeshes_mut()[entry];
        entry.face_count = face_count;
        entry.unk4c = i32::from(face_count == 0);
    }
    recompute_face_data_index(&mut map.nva, map.profile);
    Ok(edit)
}

/// The name of the text that says why a new model can't be added to a map, or `None` if it can.
pub fn why_not_add(map: &NavigationMap) -> Option<&'static str> {
    if map.profile.name_id_kind == NameIdKind::None {
        Some("MAP_Navigation_Model_Error_Add_No_Rule")
    } else if map.navmeshes().iter().any(|entry| quarter_of(entry, map.profile).is_some()) {
        Some("MAP_Navigation_Model_Error_Add_Quarters")
    } else {
        None
    }
}

/// The lowest ModelID from a value up that no entry of the map has.
pub fn next_free_model_id(map: &NavigationMap, from: i32) -> i32 {
    let used: BTreeSet<_> = map.navmeshes().iter().map(|entry| entry.model_id).collect();
    (from.max(0)..=i32::MAX).find(|id| !used.contains(id)).unwrap_or(i32::MAX)
}

/// Adds a new model with these n and o files: an n entry at the end of the n half of the NVA's list and an o entry at the end
/// of the o half, as the game's files have them. The n entry's position gives the NameIDs, so no existing one changes. The o
/// half moves down by one, and the gates pointing into it follow. The entries' other values are copied from the first n entry
/// and its o entry, and the placement from `placed_as`, the position of the entry a copied mesh is from.
///
/// Maps with quarter entries are refused: their NameIDs follow their position, which this would move. So is BB, which has no
/// one rule for NameIDs.
pub fn add(
    map: &mut NavigationMap,
    model_id: i32,
    n: &Arc<HavokDocument>,
    o: Option<&Arc<HavokDocument>>,
    placed_as: Option<usize>,
) -> EditResult<ModelEdit> {
    if let Some(reason) = why_not_add(map) {
        return Err(EditError::Refused(reason));
    }
    let documents = documents_by_set(map, n, o)?;
    let profile = map.profile;
    let list = map.navmeshes();
    if !(0..=999_999).contains(&model_id) || list.iter().any(|entry| entry.model_id == model_id) {
        return Err(EditError::Refused("MAP_Navigation_Generate_Error_Model_Id"));
    }
    let is_n = |entry: &&Navmesh| set_of(entry, profile) == NavmeshSet::N;
    let n_count = list.iter().filter(is_n).count();
    if !list[..n_count].iter().all(|entry| is_n(&entry)) {
        return Err(EditError::Refused("MAP_Navigation_Model_Error_Add_Order"));
    }
    let has_name_id = |name_id: u32| list.iter().find(|entry| entry.name_id as u32 == name_id);
    let name_id = (profile.expected_name_id(&map.name_base, n_count, model_id))
        .ok_or(EditError::Refused("MAP_Navigation_Generate_Error_Model_Id"))?;
    let o_name_id = profile.mirror_of(name_id);
    if has_name_id(name_id).is_some() || (profile.has_o_set && has_name_id(o_name_id).is_some()) {
        return Err(EditError::Refused("MAP_Navigation_Model_Error_Add_NameID"));
    }

    let template_n = list.iter().find(is_n);
    let template_o = template_n.and_then(|n| has_name_id(profile.mirror_of(n.name_id as u32))).or(template_n);
    let placed_as = placed_as.and_then(|entry| list.get(entry));
    let mut edit = ModelEdit::new();
    let mut new_entries = Vec::new();
    for (set, document, face_count) in documents {
        let (template, name_id) = match set {
            NavmeshSet::N => (template_n, name_id),
            NavmeshSet::O => (template_o, o_name_id),
        };
        let mut entry = new_entry(template, profile);
        entry.name_id = name_id as i32;
        entry.model_id = model_id;
        entry.face_count = face_count;
        entry.unk4c = i32::from(face_count == 0);
        if let Some(source) = placed_as {
            place_as(&mut entry, source);
        }
        new_entries.push(entry);
        edit.files.push(file_change(map, mesh_name(&map.name_base, set, model_id), document));
    }

    let section = map.nva.navmeshes.as_mut();
    let list = &mut section.ok_or_else(|| Error::invalid_operation("The NVA has no list of navmeshes."))?.entries;
    // With no o set, the n entry goes at the end, past every gate's navmesh
    for gate in list.iter_mut().flat_map(|entry| &mut entry.gate_nodes) {
        if i32::from(gate.connected_navmesh_index) >= n_count as i32 {
            gate.connected_navmesh_index = gate.connected_navmesh_index.wrapping_add(1);
        }
    }
    let mut new_entries = new_entries.into_iter();
    list.splice(n_count..n_count, new_entries.next());
    list.extend(new_entries);
    edit.added = Some((n_count, profile.has_o_set.then(|| list.len() - 1)));
    recompute_face_data_index(&mut map.nva, profile);
    Ok(edit)
}

fn new_entry(template: Option<&Navmesh>, profile: &NavGameProfile) -> Navmesh {
    let mut entry = Navmesh::default();
    if let Some(template) = template {
        place_as(&mut entry, template);
        entry.unk3c = template.unk3c;
        entry.unk44 = template.unk44;
        entry.unk50 = profile.new_entry_unk50;
        entry.unk54 = template.unk54;
        entry.unk58 = template.unk58;
        entry.unk5c = template.unk5c;
    }
    entry
}

/// Removes the gates that lead to the navmeshes at some positions, and those navmeshes' own.
fn remove_gates_to(list: &mut [Navmesh], positions: &BTreeSet<usize>, profile: &NavGameProfile) {
    let leads_there =
        |gate: &GateNode| usize::try_from(gate.connected_navmesh_index).is_ok_and(|target| positions.contains(&target));
    for i in (0..list.len()).filter(|i| !positions.contains(i)) {
        for gate in (0..list[i].gate_nodes.len()).rev() {
            if leads_there(&list[i].gate_nodes[gate]) {
                remove_gate(list, i, gate, profile);
            }
        }
    }
    for &position in positions {
        if let Some(entry) = list.get_mut(position) {
            entry.gate_nodes.clear();
        }
    }
}

/// Takes one gate out of a navmesh's list: its column out of the costs of the owner's other gates, and out of the
/// `node_sub_id` of gates elsewhere, which becomes -1 for this gate and moves down for the owner's later ones.
pub(crate) fn remove_gate(list: &mut [Navmesh], owner: usize, gate: usize, profile: &NavGameProfile) {
    list[owner].gate_nodes.remove(gate);
    for other in &mut list[owner].gate_nodes {
        let costs = &mut other.neighbour_gate_node_costs;
        if gate < costs.len() {
            costs.remove(gate);
            // Costs that aren't one for each gate are padded to 16
            if !profile.gate_costs_per_gate {
                costs.push(-1);
            }
        }
    }
    for other in list.iter_mut().flat_map(|entry| &mut entry.gate_nodes) {
        if i64::from(other.connected_navmesh_index) != owner as i64 {
            continue;
        }
        match i64::from(other.node_sub_id).cmp(&(gate as i64)) {
            std::cmp::Ordering::Greater => other.node_sub_id -= 1,
            std::cmp::Ordering::Equal => other.node_sub_id = -1,
            std::cmp::Ordering::Less => {}
        }
    }
}

/// A document written and read back, so that it only has the objects its file will.
pub fn reload(document: &HavokDocument) -> Result<HavokDocument> {
    HavokDocument::read(&document.write()?, document.profile, document.compendium.as_ref())
}

/// An empty navmesh file in the form the game's most common empty files have: the root holds only the navmesh, without
/// faces, edges and vertices, and in DS3, BB and Sekiro also the file's cost graph, without nodes.
pub fn empty_copy(document: &HavokDocument) -> Result<HavokDocument> {
    let mut copy = reload(document)?;
    let root = tree::root_container(&copy);
    let graph = cost_graphs(&copy).first().copied();
    let objects = &mut copy.objects;
    let mesh_id = tree::first_mesh(objects)?;

    let mut mesh = NavMesh::read(objects, mesh_id)?;
    mesh.faces.clear();
    mesh.edges.clear();
    mesh.vertices.clear();
    mesh.face_data.clear();
    mesh.edge_data.clear();
    mesh.write(objects, mesh_id)?;
    nav::clear_streaming_sets(objects, mesh_id)?;
    nav::drop_clearance_seeding(objects, mesh_id)?;

    if let Some(graph) = graph {
        DirectedGraph::default().write(objects, graph)?;
    }
    if let Some(root) = root {
        nav::keep_only_variants(objects, root, |_, object| {
            object == Some(mesh_id) || (graph.is_some() && object == graph)
        })?;
    }
    reload(&copy)
}

/// The cost graphs of a file. Only the Havok versions of Bloodborne, DS3 and Sekiro have any that are edited.
pub(crate) fn cost_graphs(document: &HavokDocument) -> Vec<ObjectId> {
    let objects = &document.objects;
    let sdk = HavokSdk::from_version_string(objects.registry().sdk_version());
    let graphs = objects.objects_of("hkaiDirectedGraphExplicitCost").map(|(id, _)| id);
    graphs.filter(|_| matches!(sdk, HavokSdk::Hk2014 | HavokSdk::Hk2016)).collect()
}

/// A copy of a navmesh file moved by an offset: its vertices and bounds, the root box of its face trees (whose nodes are
/// stored against their parents, so they follow), the nodes of its cost graph, and the boxes of world-space user edge
/// setups. The clearance cache and the costs are distances, which a move keeps.
pub fn translated_copy(document: &HavokDocument, offset: Vector3) -> Result<HavokDocument> {
    let mut copy = reload(document)?;
    if offset == Vector3::ZERO {
        return Ok(copy);
    }
    let shift = Vector4::new(offset.x, offset.y, offset.z, 0.0);
    let root = tree::root_container(&copy);
    let graphs = cost_graphs(&copy);
    let objects = &mut copy.objects;

    let mut trees = Vec::new();
    for mediator in nav::query_mediators(objects) {
        trees.extend(nav::mediator_face_tree(objects, mediator)?);
    }
    for id in Vec::from_iter(tree::meshes(objects)) {
        let mut mesh = NavMesh::read(objects, id)?;
        mesh.vertices.iter_mut().for_each(|vertex| *vertex += shift);
        mesh.aabb.min += shift;
        mesh.aabb.max += shift;
        mesh.write(objects, id)?;
        trees.extend(nav::cached_face_tree(objects, id)?);
    }
    if let Some(root) = root {
        trees.extend(nav::loose_face_trees(objects, root)?);
    }
    for id in distinct(trees) {
        if let Some(mut tree) = FaceTree::read(objects, id)? {
            tree.domain.min += shift;
            tree.domain.max += shift;
            tree.write(objects, id)?;
        }
    }

    let ids = |objects: &sb_havok::ObjectGraph, class| Vec::from_iter(objects.objects_of(class).map(|(id, _)| id));
    for id in graphs {
        let mut graph = DirectedGraph::read(objects, id)?;
        graph.positions.iter_mut().for_each(|position| *position += shift);
        graph.write(objects, id)?;
    }
    for id in ids(objects, "hkaiUserEdgeSetupArray") {
        nav::translate_user_edge_setups(objects, id, offset)?;
    }
    Ok(copy)
}
