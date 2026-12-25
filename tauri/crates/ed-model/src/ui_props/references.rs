use std::hash::{DefaultHasher, Hash, Hasher};

use sb_contract::props::{Choice, Options};
use sb_contract::{AppError, Decoration, DocId, Project, PropertyRow, Result, Widget};
use sb_core::props::FieldOfRow;
use sb_core::reference_helpers::{self, convert_to_i64, Link};
use sb_settings::Localization;

use crate::model_core::{ModelBank, ModelDoc, ModelField, ObjectKind};
use crate::model_edits::{reference_choices, reference_field, ReferenceField};

/// What the numbers of an object refer to.
pub(super) struct References<'a> {
    pub project: &'a Project,
    pub words: &'a Localization,
    pub doc: &'a ModelDoc,
    pub object: u32,
}

impl References<'_> {
    pub fn add(&self, of: &FieldOfRow, meta: Option<&ModelField>, row: &mut PropertyRow) {
        let Some(value) = of.value else { return };
        if let Some(to) = reference_field(of.owner, &of.field.name) {
            return self.pick(to, convert_to_i64(value), row);
        }
        let Some(meta) = meta else { return };
        if !meta.param_ref.is_empty() {
            reference_helpers::add(self.project, row, &Link::param(&*meta.param_ref), value);
        }
        let Some(index) = convert_to_i64(value).and_then(|index| usize::try_from(index).ok()) else { return };
        let flver = self.doc.flver();
        let mut refer = |kind: &str, index: usize, text: Option<String>| {
            if let Some(text) = text.filter(|text| !text.is_empty()) {
                row.decorations.push(Decoration::reference(text, format!("model/select/{kind}/{index}")));
            }
        };
        if meta.dummy_ref {
            let dummy = flver.dummies.get(index);
            let text = |id| self.words.format("MODEL_Properties_Dummy_Ref_Hint", &[&index, &id]);
            refer("dummy", index, dummy.map(|dummy| text(dummy.reference_id)));
        }
        if meta.node_ref {
            // The bones of a skeleton link to each other by their places in its list. C# takes those for bones of the model
            let node = match self.skeleton(&row.path) {
                Some(bones) => bones.get(index).and_then(|bone| usize::try_from(bone.node_index).ok()),
                None => Some(index),
            };
            if let Some(node) = node {
                refer("node", node, flver.nodes.get(node).map(|node| node.name.clone()));
            }
        }
        if meta.material_ref {
            refer("material", index, flver.materials.get(index).map(|material| material.name.clone()));
        }
    }

    /// The bones that one in a skeleton is among, by the path of a field of it.
    fn skeleton(&self, path: &str) -> Option<&[sb_assets::flver::flver2::SkeletonBone]> {
        self.doc.index(ObjectKind::Skeletons, self.object)?;
        let skeletons = self.doc.flver().skeletons.as_ref()?;
        match path.split('[').next()? {
            "BaseSkeleton" => Some(&skeletons.base_skeleton),
            "AllSkeletons" => Some(&skeletons.all_skeletons),
            _ => None,
        }
    }

    /// A list of names in place of the number.
    fn pick(&self, to: ReferenceField, value: Option<i64>, row: &mut PropertyRow) {
        let name = Asked { model: self.doc.id, object: self.object, field: to }.name(self.doc);
        row.widget = Widget::Enum { options: Options::Named(name) };
        if to.is_read_only {
            row.read_only = true;
            row.help = format!("{}\n{}", row.help, self.words.get("MODEL_Properties_Reference_Maintained_TT"));
            row.help = row.help.trim().to_owned();
        }
        let there = value.filter(|value| (0..self.doc.objects(to.to).len() as i64).contains(value));
        if let Some(index) = there {
            let kind = if to.to == ObjectKind::Material { "material" } else { "node" };
            let text = self.words.get("MODEL_Properties_Reference_GoTo_TT");
            row.decorations.push(Decoration::reference(text, format!("model/select/{kind}/{index}")));
        }
    }
}

/// Which list of names a field asks for, as text for [`Options::Named`].
struct Asked {
    model: DocId,
    object: u32,
    field: ReferenceField,
}

impl Asked {
    /// `<model>/<object>/<Material or Node>/<whether there is a none>/<a number that changes with the names>`. The page keeps the
    /// lists by these names. Only bones have choices of their own, because one can't be under itself.
    fn name(&self, doc: &ModelDoc) -> String {
        let Self { model, object, field } = self;
        let mut state = DefaultHasher::new();
        let flver = doc.flver();
        let is_node = doc.index(ObjectKind::Node, *object).is_some();
        match field.to {
            ObjectKind::Material => flver.materials.iter().for_each(|material| material.name.hash(&mut state)),
            _ => flver.nodes.iter().for_each(|node| {
                node.name.hash(&mut state);
                if is_node {
                    node.parent_index.hash(&mut state);
                }
            }),
        }
        let object = if is_node { *object } else { u32::MAX };
        let none = u8::from(field.has_none);
        format!("{}/{object}/{:?}/{none}/{:x}", model.0, field.to, state.finish())
    }

    fn parse(name: &str) -> Option<Self> {
        let mut parts = name.split('/');
        let model = DocId(parts.next()?.parse().ok()?);
        let object = parts.next()?.parse().ok()?;
        let to = match parts.next()? {
            "Material" => ObjectKind::Material,
            "Node" => ObjectKind::Node,
            _ => return None,
        };
        let has_none = parts.next()? == "1";
        Some(Self { model, object, field: ReferenceField { to, has_none, is_read_only: false } })
    }
}

/// The names to pick from. A bone's own parents don't have the bones that it can't be under.
pub(super) fn options(project: &Project, name: &str) -> Result<Vec<Choice>> {
    let Asked { model, object, field } =
        Asked::parse(name).ok_or_else(|| AppError::not_found(format!("There are no options \"{name}\"")))?;
    let doc = project.parts.get::<ModelBank>()?.open(model)?;
    let choices = reference_choices(&project.shared.get::<Localization>(), doc, object, field);
    let choice =
        |choice: crate::model_edits::ReferenceChoice| Choice { value: choice.index.to_string(), label: choice.label };
    Ok(choices.into_iter().filter(|choice| !choice.is_blocked).map(choice).collect())
}
