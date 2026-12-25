//! What would break the save of a model, or the model in the game (`ModelCheckRules.cs`). The models of the games must have no
//! errors by these rules, or nobody could save them.

use std::collections::{HashMap, HashSet};

use sb_assets::flver::flver2::{Flver2, Mesh, SkeletonBone};
use sb_assets::flver::{flver0, LayoutMember, LayoutSemantic, LayoutType, Node};
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

use crate::model_edits::remapper::{layout_members, uses_bone_indices, uses_mesh_bone_table};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, TS)]
#[ts(rename = "ModelProblemSeverity")]
pub enum Severity {
    /// The save fails, or writes a model that the game can't use.
    Error,
    /// Probably a mistake.
    Warning,
    /// Worth knowing. The models of the games have it, too.
    Info,
}

/// The object with a problem, by its index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    Model,
    Mesh(usize),
    Node(usize),
    Dummy(usize),
    Skeletons,
}

/// What is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    Material {
        index: i32,
        materials: usize,
    },
    Node {
        field: String,
        index: i32,
        nodes: usize,
        count: usize,
    },
    Layout {
        buffer: usize,
        index: i32,
        layouts: usize,
    },
    /// Vertices name an entry past the bone table of their mesh.
    VertexBoneTable {
        vertices: usize,
        first: i32,
        bones: usize,
    },
    VertexNode {
        vertices: usize,
        first: i32,
        nodes: usize,
    },
    FaceIndex {
        faces: usize,
        count: usize,
        first: i32,
        vertices: usize,
    },
    /// Vertices that nothing writes.
    NoVertexBuffer {
        vertices: usize,
    },
    /// The parents of a bone lead back to it.
    ParentLoop {
        parent: i16,
    },
    /// A link between bones doesn't agree with their parents.
    SiblingChain {
        field: &'static str,
        index: i16,
    },
    NoSkeletons {
        version: i32,
    },
    SkeletonLink {
        field: String,
        index: i16,
        bones: usize,
    },
    /// Demon's Souls: more than its models can have.
    Flver0Limit {
        field: &'static str,
        count: usize,
        limit: usize,
    },
    SharedDummyId {
        id: i16,
        first: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub place: Place,
    pub severity: Severity,
    pub issue: Issue,
}

/// The first version with skeletons.
const SKELETONS_VERSION: i32 = 0x2001A;

impl Issue {
    /// Problems of a model are listed by this (`ModelCheckKind`).
    pub fn order(&self) -> usize {
        match self {
            Self::Material { .. } => 0,
            Self::Node { .. } => 1,
            Self::Layout { .. } => 2,
            Self::VertexBoneTable { .. } => 3,
            Self::VertexNode { .. } => 4,
            Self::FaceIndex { .. } => 5,
            Self::NoVertexBuffer { .. } => 6,
            Self::ParentLoop { .. } => 7,
            Self::SiblingChain { .. } => 8,
            Self::NoSkeletons { .. } => 9,
            Self::SkeletonLink { .. } => 10,
            Self::Flver0Limit { .. } => 11,
            Self::SharedDummyId { .. } => 12,
        }
    }

    pub fn text(&self, words: &Localization) -> String {
        match self {
            Self::Material { index, materials } => {
                words.format("MODEL_SaveCheck_Issue_Material", &[&"MaterialIndex", index, materials])
            }
            Self::Node { field, index, nodes, count: 1 } => {
                words.format("MODEL_SaveCheck_Issue_Node", &[field, index, nodes])
            }
            Self::Node { field, index, nodes, count } => {
                words.format("MODEL_SaveCheck_Issue_Node_Many", &[field, count, index, nodes])
            }
            Self::Layout { buffer, index, layouts } => {
                let field = format!("VertexBuffers[{buffer}].LayoutIndex");
                words.format("MODEL_SaveCheck_Issue_Layout", &[&field, index, layouts])
            }
            Self::VertexBoneTable { vertices, first, bones } => {
                words.format("MODEL_SaveCheck_Issue_Vertex_Bone_Table", &[vertices, first, bones])
            }
            Self::VertexNode { vertices, first, nodes } => {
                words.format("MODEL_SaveCheck_Issue_Vertex_Node", &[vertices, first, nodes])
            }
            Self::FaceIndex { faces, count, first, vertices } => {
                let field = format!("FaceSets[{faces}].Indices");
                words.format("MODEL_SaveCheck_Issue_Face_Index", &[&field, count, first, vertices])
            }
            Self::NoVertexBuffer { vertices } => {
                words.format("MODEL_SaveCheck_Issue_Vertex_Buffer_Missing", &[vertices])
            }
            Self::ParentLoop { parent } => words.format("MODEL_SaveCheck_Issue_Parent_Loop", &[parent]),
            Self::SiblingChain { field, index } => words.format("MODEL_SaveCheck_Issue_Sibling_Chain", &[field, index]),
            Self::NoSkeletons { version } => {
                words.format("MODEL_SaveCheck_Issue_Missing_Skeleton_Set", &[&format!("0x{version:X}")])
            }
            Self::SkeletonLink { field, index, bones } => {
                words.format("MODEL_SaveCheck_Issue_Skeleton_Link", &[field, index, bones])
            }
            Self::Flver0Limit { field, count, limit } => {
                words.format("MODEL_SaveCheck_Issue_Flver0_Limit", &[field, count, limit])
            }
            Self::SharedDummyId { id, first } => words.format("MODEL_SaveCheck_Issue_Duplicate_Dummy_ID", &[id, first]),
        }
    }
}

/// `is_flver0`: it is saved as a model of Demon's Souls.
pub fn check(flver: &Flver2, is_flver0: bool) -> Vec<Finding> {
    let mut check = Check { flver, found: Vec::new() };
    check.skeletons();
    for index in 0..flver.meshes.len() {
        check.mesh(index);
    }
    check.nodes();
    check.dummies();
    if is_flver0 {
        check.flver0_limits();
    }
    check.found
}

struct Check<'a> {
    flver: &'a Flver2,
    found: Vec<Finding>,
}

fn is_in(index: impl Into<i32>, count: usize) -> bool {
    usize::try_from(index.into()).is_ok_and(|index| index < count)
}

/// -1 means none.
fn is_in_or_none(index: impl Into<i32>, count: usize) -> bool {
    let index = index.into();
    index == -1 || is_in(index, count)
}

impl Check<'_> {
    fn add(&mut self, place: Place, severity: Severity, issue: Issue) {
        self.found.push(Finding { place, severity, issue });
    }

    fn error(&mut self, place: Place, issue: Issue) {
        self.add(place, Severity::Error, issue);
    }

    fn no_node(&mut self, place: Place, field: impl Into<String>, index: impl Into<i32>) {
        let issue = Issue::Node { field: field.into(), index: index.into(), nodes: self.flver.nodes.len(), count: 1 };
        self.error(place, issue);
    }

    fn skeletons(&mut self) {
        let Some(skeletons) = &self.flver.skeletons else {
            let version = self.flver.header.version;
            if version >= SKELETONS_VERSION {
                self.error(Place::Model, Issue::NoSkeletons { version });
            }
            return;
        };
        self.skeleton("BaseSkeleton", &skeletons.base_skeleton);
        self.skeleton("AllSkeletons", &skeletons.all_skeletons);
    }

    fn skeleton(&mut self, list: &str, bones: &[SkeletonBone]) {
        for (index, bone) in bones.iter().enumerate() {
            if !is_in(bone.node_index, self.flver.nodes.len()) {
                self.no_node(Place::Skeletons, format!("{list}[{index}].NodeIndex"), bone.node_index);
            }
            let links = [
                ("ParentIndex", bone.parent_index),
                ("FirstChildIndex", bone.first_child_index),
                ("NextSiblingIndex", bone.next_sibling_index),
                ("PreviousSiblingIndex", bone.previous_sibling_index),
            ];
            for (name, link) in links {
                if !is_in_or_none(link, bones.len()) {
                    let field = format!("{list}[{index}].{name}");
                    self.error(Place::Skeletons, Issue::SkeletonLink { field, index: link, bones: bones.len() });
                }
            }
        }
    }

    fn mesh(&mut self, index: usize) {
        let flver = self.flver;
        let (mesh, place) = (&flver.meshes[index], Place::Mesh(index));
        let (materials, nodes, layouts) = (flver.materials.len(), flver.nodes.len(), flver.buffer_layouts.len());
        if !is_in(mesh.material_index, materials) {
            self.error(place, Issue::Material { index: mesh.material_index, materials });
        }
        let mut bad = mesh.bone_indices.iter().copied().filter(|bone| !is_in(*bone, nodes));
        if let Some(index) = bad.next() {
            self.error(place, Issue::Node { field: "BoneIndices".to_owned(), index, nodes, count: 1 + bad.count() });
        }
        let mut has_layouts = true;
        for (buffer, index) in mesh.vertex_buffers.iter().map(|buffer| buffer.layout_index).enumerate() {
            if !is_in(index, layouts) {
                has_layouts = false;
                self.error(place, Issue::Layout { buffer, index, layouts });
            }
        }
        if mesh.vertex_buffers.is_empty() && !mesh.vertices.is_empty() {
            self.error(place, Issue::NoVertexBuffer { vertices: mesh.vertices.len() });
        }
        self.faces(mesh, place);
        let has_bones = has_layouts && self.vertex_bones(mesh, place);
        // The node of a mesh only counts when its vertices name none. Rigid meshes of every game have one past the end. Even
        // where it counts some models of the games have that
        if !has_bones && !is_in_or_none(mesh.node_index, nodes) {
            let issue = Issue::Node { field: "NodeIndex".to_owned(), index: mesh.node_index, nodes, count: 1 };
            self.add(place, Severity::Info, issue);
        }
    }

    fn faces(&mut self, mesh: &Mesh, place: Place) {
        let vertices = mesh.vertices.len();
        // Begins a new strip, as long as no vertex has this number
        let is_restart = |index: i32| vertices < 0xFFFF && (index == 0xFFFF || index == -1);
        for (faces, set) in mesh.face_sets.iter().enumerate() {
            let mut bad = set.indices.iter().copied().filter(|index| !is_in(*index, vertices) && !is_restart(*index));
            if let Some(first) = bad.next() {
                let count = 1 + bad.count();
                self.error(place, Issue::FaceIndex { faces, count, first, vertices });
            }
        }
    }

    /// The bones that vertices name: by the bone table of the mesh in older versions. Only those with a weight count, or all
    /// when there are no weights. Those of rigid meshes name one by the W of the normal. False when they name none.
    fn vertex_bones(&mut self, mesh: &Mesh, place: Place) -> bool {
        let flver = self.flver;
        let has_member = |is_it: fn(&LayoutMember) -> bool| layout_members(flver, mesh).any(is_it);
        let has_indices = uses_bone_indices(flver, mesh);
        let has_weights = has_member(|member| member.semantic == LayoutSemantic::BoneWeights);
        let has_normal_w = has_member(|member| {
            member.semantic == LayoutSemantic::Normal
                && matches!(member.r#type, LayoutType::UByte4 | LayoutType::Byte4E)
        });
        let has_normal_w = !has_indices && !mesh.use_bone_weights && has_normal_w;
        let has_table = uses_mesh_bone_table(flver);
        // An empty table means that the vertices aren't bound by it
        if mesh.vertices.is_empty() || !has_indices && !has_normal_w || has_table && mesh.bone_indices.is_empty() {
            return false;
        }
        let limit = if has_table { mesh.bone_indices.len() } else { flver.nodes.len() };
        let mut bad = mesh.vertices.iter().filter_map(|vertex| {
            if !has_indices {
                return Some(vertex.normal_w).filter(|index| !is_in(*index, limit));
            }
            let mut bones = vertex.bone_indices.iter().zip(&vertex.bone_weights);
            let is_bad = |(index, weight): &(&i32, &f32)| (!has_weights || **weight != 0.0) && !is_in(**index, limit);
            bones.find(is_bad).map(|(index, _)| *index)
        });
        if let Some(first) = bad.next() {
            let vertices = 1 + bad.count();
            let issue = match has_table {
                true => Issue::VertexBoneTable { vertices, first, bones: limit },
                false => Issue::VertexNode { vertices, first, nodes: limit },
            };
            self.error(place, issue);
        }
        true
    }

    fn nodes(&mut self) {
        let nodes = &self.flver.nodes;
        let mut has_links = true;
        for (index, node) in nodes.iter().enumerate() {
            for (field, link) in links(node) {
                if !is_in_or_none(link, nodes.len()) {
                    has_links = false;
                    self.no_node(Place::Node(index), field, link);
                }
            }
        }
        // The rest follows the links
        if has_links && !self.parent_loops() {
            self.sibling_chains();
        }
    }

    fn parent_loops(&mut self) -> bool {
        let nodes = &self.flver.nodes;
        let mut has_loop = false;
        for (index, node) in nodes.iter().enumerate() {
            let parent = |node: &&Node| get(nodes, node.parent_index);
            // One that leads into a loop has no end either
            if std::iter::successors(parent(&node), parent).nth(nodes.len()).is_some() {
                has_loop = true;
                self.error(Place::Node(index), Issue::ParentLoop { parent: node.parent_index });
            }
        }
        has_loop
    }

    /// The first child of a bone has it as its parent and none before it, siblings have one parent and name each other, and
    /// every child is found from its parent. One finding for each bone. Nothing shows that the games need these links.
    fn sibling_chains(&mut self) {
        let nodes = &self.flver.nodes;
        let mut flagged = HashSet::new();
        let mut flag = |index: usize, field, link| {
            if flagged.insert(index) {
                self.add(Place::Node(index), Severity::Warning, Issue::SiblingChain { field, index: link });
            }
        };
        for (index, node) in nodes.iter().enumerate() {
            let is_it = |link: i16| i32::from(link) == index as i32;
            let [_, (first, child), (next, after), (previous, before)] = links(node);
            if get(nodes, child).is_some_and(|child| !is_it(child.parent_index) || child.previous_sibling_index != -1) {
                flag(index, first, child);
            }
            let is_sibling = |other: &Node| other.parent_index == node.parent_index;
            if get(nodes, after).is_some_and(|after| !is_sibling(after) || !is_it(after.previous_sibling_index)) {
                flag(index, next, after);
            }
            if get(nodes, before).is_some_and(|before| !is_sibling(before) || !is_it(before.next_sibling_index)) {
                flag(index, previous, before);
            }
        }
        let mut reached = vec![false; nodes.len()];
        for (index, node) in nodes.iter().enumerate() {
            let mut child = node.first_child_index;
            // A chain can lead back into itself
            for _ in 0..=nodes.len() {
                let Some(node) = get(nodes, child) else { break };
                if i32::from(node.parent_index) == index as i32 {
                    reached[child as usize] = true;
                }
                child = node.next_sibling_index;
            }
        }
        for (index, node) in nodes.iter().enumerate() {
            if node.parent_index != -1 && !reached[index] {
                flag(index, "ParentIndex", node.parent_index);
            }
        }
    }

    fn dummies(&mut self) {
        let nodes = self.flver.nodes.len();
        let mut firsts = HashMap::new();
        for (index, dummy) in self.flver.dummies.iter().enumerate() {
            let place = Place::Dummy(index);
            for (field, bone) in
                [("ParentBoneIndex", dummy.parent_bone_index), ("AttachBoneIndex", dummy.attach_bone_index)]
            {
                if !is_in_or_none(bone, nodes) {
                    self.no_node(place, field, bone);
                }
            }
            // The games spread an effect or a hitbox over several dummies like this
            let first = *firsts.entry(dummy.reference_id).or_insert(index);
            if first != index {
                self.add(place, Severity::Info, Issue::SharedDummyId { id: dummy.reference_id, first });
            }
        }
    }

    /// What `ToFlver0` refuses.
    fn flver0_limits(&mut self) {
        const MATERIALS: usize = u8::MAX as usize + 1;
        const BONES: usize = flver0::Mesh::MAX_BONE_COUNT;
        let flver = self.flver;
        let mut limit = |place, field, count, limit| {
            self.error(place, Issue::Flver0Limit { field, count, limit });
        };
        let materials = flver.materials.len();
        if materials > MATERIALS {
            limit(Place::Model, "Materials", materials, MATERIALS);
        }
        for (index, mesh) in flver.meshes.iter().enumerate() {
            if mesh.bone_indices.len() > BONES {
                limit(Place::Mesh(index), "BoneIndices", mesh.bone_indices.len(), BONES);
            }
            if mesh.vertex_buffers.is_empty() && mesh.vertices.is_empty() {
                limit(Place::Mesh(index), "VertexBuffers", 0, 1);
            }
        }
    }
}

fn get(nodes: &[Node], index: i16) -> Option<&Node> {
    nodes.get(usize::try_from(index).ok()?)
}

fn links(node: &Node) -> [(&'static str, i16); 4] {
    [
        ("ParentIndex", node.parent_index),
        ("FirstChildIndex", node.first_child_index),
        ("NextSiblingIndex", node.next_sibling_index),
        ("PreviousSiblingIndex", node.previous_sibling_index),
    ]
}
