//! What is shown beside the list and the fields.

use ed_param::bank::ParamDoc;
use ed_preview::composition::stores_modes;
use sb_contract::{AppError, DocId, Project, Registry, Result};
use sb_project::project_model::names::culture_key;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::facegen_core::{docs_of_users, FaceParams, FaceRow, FaceUser, FaceView, FieldSearch, ShownFace};

pub fn register(r: &mut Registry) {
    r.query("facegen/panel", panel);
    r.edit("facegen/param", |project, args: ShowFaceParam| {
        let params = FaceParams::of(project)?;
        let doc = doc_of(&params, args.doc)?;
        project.parts.get::<FaceView>()?.show_param(project, doc)
    });
    r.edit("facegen/search", |project, args: SearchFaceFields| {
        let search = FieldSearch { text: args.text, exact: args.exact };
        project.parts.get::<FaceView>()?.search_fields(project, search);
        Ok(())
    });
    r.query("facegen/references", references);
    r.edit("facegen/references/dress", dress);
}

/// Lists the faces of a param.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct ShowFaceParam {
    pub doc: DocId,
}

/// Narrows the fields that `facegen/face` gives for view 0.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct SearchFaceFields {
    pub text: String,
    pub exact: bool,
}

/// What the editor shows. It changes with every `view-changed` of the editor, with one of the editor `param` (the params were read
/// again), and with its `docs`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FacePanel {
    /// Null when the game has no param with faces.
    pub param: Option<DocId>,
    pub param_name: String,
    /// Whether it is the one that characters point at.
    pub is_referenced: bool,
    /// Whether its fields are the coefficients of the model and not the sliders of the character creator.
    pub stores_modes: bool,
    pub total: usize,
    pub face: Option<ShownFaceInfo>,
    /// In the order of the param. The shown one when no others are.
    pub selected: Vec<u32>,
    pub search: String,
    pub exact: bool,
    /// The group of fields that was copied last.
    pub copied: Option<CopiedInfo>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ShownFaceInfo {
    pub row: u32,
    /// In the game.
    pub id: i32,
    pub name: String,
    /// The ID and the name.
    pub label: String,
    /// Whether the game doesn't have it.
    pub is_new: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct CopiedInfo {
    pub title: String,
    pub param: String,
}

fn no_param() -> AppError {
    AppError::not_found("The param has no faces, or isn't there any more")
}

/// A face param by its id.
pub fn doc_of<'a>(params: &FaceParams<'a>, doc: DocId) -> Result<&'a ParamDoc> {
    params.docs().find(|other| other.id == doc).ok_or_else(no_param)
}

/// Whether characters point at the faces of a param.
pub fn is_referenced(params: &FaceParams, doc: &ParamDoc) -> bool {
    params.referenced().is_some_and(|referenced| referenced.id == doc.id)
}

fn panel(project: &Project, (): ()) -> Result<FacePanel> {
    let params = FaceParams::of(project)?;
    let view = project.parts.get::<FaceView>()?;
    let mut panel = FacePanel { version: project.version(), ..FacePanel::default() };
    // First, as a face that was deleted isn't shown any more
    let shown = view.shown(&params);
    let Some(doc) = view.param(&params) else { return Ok(panel) };
    panel.docs = vec![doc.id];
    panel.param = Some(doc.id);
    panel.param_name = doc.name.clone();
    panel.is_referenced = is_referenced(&params, doc);
    panel.stores_modes = stores_modes(doc.param());
    panel.total = doc.rows().len();
    let info = |face: ShownFace| {
        let (doc, index) = params.find(face.row)?;
        let name = doc.param().rows()[index].name.clone().unwrap_or_default();
        let is_new = params.vanilla(doc, face.id).is_none();
        let label = FaceRow::of(doc, index).label;
        Ok::<_, AppError>(ShownFaceInfo { row: face.row, id: face.id, name, label, is_new })
    };
    panel.face = shown.map(info).transpose()?;
    panel.selected = view.selected(&params);
    let search = view.fields();
    (panel.search, panel.exact) = (search.text, search.exact);
    panel.copied = view.copied().map(|copied| CopiedInfo { title: copied.title, param: copied.param });
    Ok(panel)
}

/// Who has the shown face, and who points at one that isn't there. It changes with every `view-changed` of the editor and of the
/// editor `param`, and with its `docs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct FaceReferences {
    /// The param that characters point at, when the one that is shown is another.
    pub other: Option<String>,
    /// Null when no face is shown.
    pub users: Option<Vec<FaceRow>>,
    pub missing: Vec<MissingFace>,
    /// Currently previewed CharaInitParam ID. A manual loadout has no selected row.
    pub dressed: Option<i32>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

/// A character whose face isn't there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct MissingFace {
    pub row: FaceRow,
    /// The ID that it points at.
    pub face: i32,
}

fn references(project: &Project, (): ()) -> Result<FaceReferences> {
    let params = FaceParams::of(project)?;
    let view = project.parts.get::<FaceView>()?;
    let shown = view.shown(&params);
    let referenced = params.referenced();
    let is_other = view.param(&params).zip(referenced).is_some_and(|(shown, referenced)| shown.id != referenced.id);
    let users = params.users();
    let sorted = |users: &[FaceUser<'_>]| {
        let mut rows: Vec<_> =
            users.iter().map(|user| MissingFace { row: FaceRow::of(user.doc, user.index), face: user.face }).collect();
        rows.sort_by_cached_key(|user| (culture_key(&user.row.param), user.row.id));
        rows
    };
    let of_face = |id: i32| sorted(users.of(id)).into_iter().map(|user| user.row).collect();
    let outfit = view.outfit();
    Ok(FaceReferences {
        other: referenced.filter(|_| is_other).map(|doc| doc.name.clone()),
        users: shown.filter(|_| !is_other).map(|face| of_face(face.id)),
        missing: sorted(&users.missing),
        dressed: outfit.row.filter(|&id| !outfit.individual && id >= 0),
        version: project.version(),
        docs: docs_of_users(&params),
    })
}

/// Use the project's stable row key to check a menu opened before a face switch,
/// reassignment or deletion. Preserve the independent parts tab and edit history.
fn dress(project: &mut Project, row: Option<u32>) -> Result<()> {
    let view = project.parts.get::<FaceView>()?;
    let mut outfit = view.outfit();
    outfit.row = match row {
        None => None,
        Some(key) => {
            let user = references(project, ())?
                .users
                .into_iter()
                .flatten()
                .find(|user| user.row == key && user.param == "CharaInitParam" && user.id >= 0)
                .ok_or_else(|| AppError::conflict("This character no longer wears the selected face"))?;
            Some(user.id)
        }
    };
    outfit.individual = false;
    view.set_outfit(project, outfit);
    Ok(())
}
