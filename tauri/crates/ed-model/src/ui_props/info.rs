use sb_contract::event::ViewChange;
use sb_contract::{AppError, DocId, Project, Registry, Result};
use sb_core::props::short_name;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::model_core::{ModelBank, ModelDoc, ModelViews, ObjectKind};
use crate::model_edits::OfView;
use crate::ui_lists::Search;

pub(super) fn register(r: &mut Registry) {
    r.query("model/properties/info", info);
    r.edit("model/properties/search", search);
    r.edit("model/edge/place", place_edge);
}

/// What the panel shows beside the fields.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PropertiesInfo {
    /// What can be edited: the selected objects, if they are of one type. Empty with a reason in `mixed` or `collision`, or
    /// because nothing is selected.
    pub objects: Vec<u32>,
    /// The type of the objects.
    pub type_name: Option<String>,
    /// The types of what is selected, when there are several.
    pub mixed: Vec<String>,
    /// The collision is selected, which has no fields here.
    pub collision: Option<CollisionInfo>,
    /// The EDGE file is selected.
    pub edge: Option<EdgeInfo>,
    /// The path in the only material that is selected.
    pub material: Option<String>,
    /// The file of the model, as the project has it.
    pub file: Option<String>,
    /// As `model/properties/search` set it.
    pub search: String,
    pub exact: bool,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct CollisionInfo {
    pub name: String,
    /// The binder beside the model's own that has it.
    pub binder: Option<String>,
}

/// Whose space the points of an EDGE file are in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct EdgeInfo {
    /// Sekiro: the collision that has the file. The points are in its space, and the file isn't saved here. Null when the file is
    /// the model's own.
    pub collision: Option<String>,
    /// The map pieces with this model and the collision that places each, by their names in the map.
    pub placements: Vec<String>,
    /// The one that the viewport shows.
    pub placement: usize,
}

fn info(project: &Project, args: OfView) -> Result<PropertiesInfo> {
    let view = project.parts.get::<ModelViews>()?.get(args.view)?;
    let Search { text, exact } = view.page.properties.clone();
    let mut info = PropertiesInfo { search: text, exact, ..PropertiesInfo::default() };
    let Some(model) = view.model() else { return Ok(info) };
    let bank = project.parts.get::<ModelBank>()?;
    let doc = bank.open(model)?;
    let selected = view.selection();
    info.file = Some(bank.container(doc.container)?.path.as_str().to_owned());
    info.docs = vec![model];
    let type_of = |object: &u32| match doc.object(*object) {
        Some(object) => short_name(&object.object_type().name).to_owned(),
        // The collision
        None => "HKX".to_owned(),
    };
    let mut types: Vec<_> = Vec::new();
    for ty in selected.iter().map(type_of) {
        if !types.contains(&ty) {
            types.push(ty);
        }
    }
    let kind = |object: &u32| doc.place(*object).map(|place| place.0);
    match (selected, &types[..]) {
        ([], _) => {}
        (_, [_, _, ..]) => info.mixed = types,
        ([first, ..], _) if kind(first) == Some(ObjectKind::Collision) => {
            info.collision = doc
                .collision()
                .map(|collision| CollisionInfo { name: collision.name.clone(), binder: collision.binder.clone() });
        }
        ([first, others @ ..], _) => {
            info.objects = selected.to_vec();
            info.type_name = types.pop();
            info.edge = (kind(first) == Some(ObjectKind::Edge)).then(|| edge(doc));
            if let ([], Some(material)) = (others, doc.index(ObjectKind::Material, *first)) {
                info.material = doc.flver().materials.get(material).map(|material| material.mtd.clone());
            }
        }
    }
    Ok(info)
}

fn edge(doc: &ModelDoc) -> EdgeInfo {
    let number = doc.name.rsplit('_').next().unwrap_or(&doc.name);
    let placements = doc.edge_placements();
    let label =
        |placement: &crate::model_core::EdgePlacement| format!("{} / {}", placement.map_piece, placement.collision);
    EdgeInfo {
        collision: doc.is_edge_of_map().then(|| format!("h{number}")),
        placements: placements.iter().map(label).collect(),
        placement: doc.edge_placement.min(placements.len().saturating_sub(1)),
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SearchModelProperties")]
pub struct SearchProperties {
    pub view: u32,
    /// For names of fields, or for values after `val:`.
    pub text: String,
    pub exact: bool,
}

fn search(project: &mut Project, args: SearchProperties) -> Result<()> {
    let SearchProperties { view, text, exact } = args;
    let page = ModelViews::page_mut(project, view)?;
    let asked = Search { text, exact };
    if page.properties != asked {
        page.properties = asked;
        ModelViews::emit(project, view, ViewChange::Filter);
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct PlaceEdge {
    pub view: u32,
    /// An index into `placements`.
    pub placement: usize,
}

/// Shows the EDGE file of a map where another map piece has it. It changes nothing that is saved, so there is no step to undo.
fn place_edge(project: &mut Project, args: PlaceEdge) -> Result<()> {
    let model = project.parts.get::<ModelViews>()?.get(args.view)?.model();
    let gone = || AppError::not_found("The map has no such map piece");
    let doc = project.parts.get_mut::<ModelBank>()?.open_mut(model.ok_or_else(gone)?)?;
    if args.placement >= doc.edge_placements().len() {
        return Err(gone());
    }
    doc.edge_placement = args.placement;
    ModelViews::emit(project, args.view, ViewChange::Filter);
    Ok(())
}
