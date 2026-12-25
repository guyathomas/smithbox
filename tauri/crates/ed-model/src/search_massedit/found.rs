//! What was found (`ModelQueryMatch`).

use sb_assets::flver::flver2::{Flver2, Header, Material, Mesh};
use sb_assets::flver::{Dummy, Node};
use sb_fields::Object;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::fields::{fields, Field};
use crate::model_core::{ModelDoc, ObjectKind};

/// What can be found in a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(rename = "ModelFoundKind")]
pub enum Kind {
    /// The root of the contents stands for it.
    Header,
    Dummy,
    Material,
    Node,
    Mesh,
}

impl Kind {
    pub(super) const ALL: [Self; 5] = [Self::Header, Self::Dummy, Self::Material, Self::Node, Self::Mesh];

    pub fn name(self) -> &'static str {
        match self {
            Self::Header => "Header",
            Self::Dummy => "Dummy",
            Self::Material => "Material",
            Self::Node => "Node",
            Self::Mesh => "Mesh",
        }
    }

    pub(super) fn shown(self, words: &Localization) -> &str {
        words.get(match self {
            Self::Header => "MODEL_SearchTool_Kind_Header",
            Self::Dummy => "MODEL_SearchTool_Kind_Dummy",
            Self::Material => "MODEL_SearchTool_Kind_Material",
            Self::Node => "MODEL_SearchTool_Kind_Node",
            Self::Mesh => "MODEL_SearchTool_Kind_Mesh",
        })
    }

    /// `None` for the header.
    pub fn object_kind(self) -> Option<ObjectKind> {
        Some(match self {
            Self::Header => return None,
            Self::Dummy => ObjectKind::Dummy,
            Self::Material => ObjectKind::Material,
            Self::Node => ObjectKind::Node,
            Self::Mesh => ObjectKind::Mesh,
        })
    }
}

#[derive(Debug, Default)]
pub(super) struct Found {
    /// Those that something was found in.
    pub models: Vec<Model>,
    pub matches: Vec<Match>,
    /// Whether there are more than were asked for.
    pub is_cut: bool,
}

#[derive(Debug, Clone)]
pub(super) struct Model {
    pub container: u32,
    pub file: String,
    pub alias: String,
    pub name: String,
}

/// An object, or a model when there is no kind.
#[derive(Debug)]
pub(super) struct Match {
    /// The index in [`Found::models`].
    pub model: u32,
    pub kind: Option<Kind>,
    /// In the list of its kind.
    pub index: usize,
    /// When the model was open.
    pub id: Option<u32>,
    /// `Dummy 100`
    pub object: String,
    /// The fields that it was found by.
    pub by: String,
    /// The object as it was, for Mass Edit.
    pub copy: Option<Copy>,
}

/// An object without the geometry.
#[derive(Debug)]
pub(super) enum Copy {
    Header(Header),
    Dummy(Dummy),
    Material(Material),
    Node(Node),
    Mesh(Box<Mesh>),
}

impl Copy {
    pub fn object(&self) -> &dyn Object {
        match self {
            Self::Header(object) => object,
            Self::Dummy(object) => object,
            Self::Material(object) => object,
            Self::Node(object) => object,
            Self::Mesh(object) => &**object,
        }
    }
}

/// An object while a model is looked through.
pub(super) enum Candidate<'a> {
    Header(&'a Header),
    Dummy(&'a Dummy),
    Material(&'a Material),
    Node(&'a Node),
    Mesh(&'a Mesh),
}

impl Candidate<'_> {
    /// What bones and materials are called, the ID of a dummy, or the place of a mesh.
    pub fn name(&self, index: usize) -> String {
        let named = |name: &String| if name.is_empty() { format!("#{index}") } else { name.clone() };
        match self {
            Self::Header(_) => String::new(),
            Self::Dummy(dummy) => dummy.reference_id.to_string(),
            Self::Material(material) => named(&material.name),
            Self::Node(node) => named(&node.name),
            Self::Mesh(_) => index.to_string(),
        }
    }

    pub fn fields(&self) -> Vec<Field> {
        match *self {
            Self::Header(object) => fields(object, None),
            Self::Dummy(object) => fields(object, None),
            Self::Material(object) => fields(object, None),
            Self::Node(object) => fields(object, None),
            Self::Mesh(object) => fields(object, Some(object.vertices.len())),
        }
    }

    pub fn copy(&self) -> Copy {
        match *self {
            Self::Header(object) => Copy::Header(object.clone()),
            Self::Dummy(object) => Copy::Dummy(object.clone()),
            Self::Material(object) => Copy::Material(object.clone()),
            Self::Node(object) => Copy::Node(object.clone()),
            Self::Mesh(mesh) => Copy::Mesh(Box::new(Mesh {
                use_bone_weights: mesh.use_bone_weights,
                material_index: mesh.material_index,
                node_index: mesh.node_index,
                bone_indices: mesh.bone_indices.clone(),
                bounding_box: mesh.bounding_box.clone(),
                ..Mesh::default()
            })),
        }
    }
}

/// The objects of a model with their kinds and places, in the order that they are listed in.
pub(super) fn candidates(flver: &Flver2) -> impl Iterator<Item = (Kind, usize, Candidate<'_>)> {
    fn of<'a, T>(objects: &'a [T], new: fn(&'a T) -> Candidate<'a>) -> Vec<Candidate<'a>> {
        objects.iter().map(new).collect()
    }
    Kind::ALL.into_iter().flat_map(|kind| {
        let objects = match kind {
            Kind::Header => vec![Candidate::Header(&flver.header)],
            Kind::Dummy => of(&flver.dummies, Candidate::Dummy),
            Kind::Material => of(&flver.materials, Candidate::Material),
            Kind::Node => of(&flver.nodes, Candidate::Node),
            Kind::Mesh => of(&flver.meshes, Candidate::Mesh),
        };
        objects.into_iter().enumerate().map(move |(index, object)| (kind, index, object))
    })
}

impl Match {
    /// The object it is now, if it is still there: the same one, or else the one at its place.
    pub fn now(&self, doc: &ModelDoc) -> Option<u32> {
        let Some(kind) = self.kind?.object_kind() else { return Some(doc.id.0) };
        let same = self.id.filter(|id| doc.index(kind, *id).is_some());
        same.or_else(|| doc.objects(kind).get(self.index).copied())
    }
}

impl Found {
    pub fn model(&self, found: &Match) -> &Model {
        &self.models[found.model as usize]
    }

    /// `m10_00_00_00  000200  Dummy 100`: with the model and its file where they aren't clear.
    pub fn label(&self, found: &Match, with_model: bool, with_file: bool) -> String {
        let model = self.model(found);
        let mut label = String::new();
        if with_file && !model.file.eq_ignore_ascii_case(&model.name) {
            label = format!("{}  ", model.file);
        }
        if with_model || found.kind.is_none() {
            label.push_str(&model.name);
        }
        if found.kind.is_some() {
            label.push_str(if with_model { "  " } else { "" });
            label.push_str(&found.object);
        }
        label
    }

    /// With the fields that it was found by.
    pub fn text(&self, found: &Match, with_model: bool, with_file: bool) -> String {
        let label = self.label(found, with_model, with_file);
        if found.by.is_empty() {
            label
        } else {
            format!("{label}  {}", found.by)
        }
    }
}
