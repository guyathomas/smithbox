use sb_contract::event::ViewChange;
use sb_contract::{AppError, DocId, HistoryId, Project, Registry, Result, Target, TaskContext};
use sb_edit::Edit;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::behavior::unread_animations;
use super::OBJECTS;
use crate::bank::{load_original, set_object_name, HavokBank};
use crate::behavior_core::Animations;
use crate::behavior_ui::{self, Chosen};
use crate::doc_model::{class_of, HavokDocs};
use crate::editor_ui::{emit, selected_object, HavokEditorId, HavokViews, OfHavokView, Search};

pub(super) fn register(r: &mut Registry) {
    r.query("havok/properties/info", |project, args: OfHavokView| info(project, args.history()));
    r.edit("havok/properties/search", search);
    r.task("havok/properties/load", |cx, args: OfHavokView| load(&cx, args.history()));
    r.task("havok/properties/name", |cx, args: NameHavokObject| name(&cx, &args));
}

/// What the panel shows beside the fields. It changes with every `view-changed` of the view, with the document, and when files
/// are saved.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HavokPropertiesInfo {
    /// What is edited: the object that is selected, or the whole file. Null without a file, and when nothing is selected in
    /// a behavior.
    pub target: Option<Target>,
    /// The class of the object. Null for an event or a variable.
    pub class: Option<String>,
    /// The name of the binder and that of the file in it.
    pub binder: Option<String>,
    pub file: Option<String>,
    /// The path of the file.
    pub path: Option<String>,
    pub is_unsaved: bool,
    /// Why the file can't be read.
    pub error: Option<AppError>,
    /// The file that `havok/properties/load` has to read something for: the game's copy, or the animations of the character.
    pub unread: Option<u32>,
    /// As `havok/properties/search` set it.
    pub search: String,
    pub exact: bool,
    pub docs: Vec<DocId>,
}

fn info(project: &Project, view: HistoryId) -> Result<HavokPropertiesInfo> {
    let state = project.parts.get::<HavokViews>()?.get(view)?;
    let Search { text, exact } = state.properties.clone();
    let mut info = HavokPropertiesInfo { search: text, exact, error: state.error(), ..HavokPropertiesInfo::default() };
    let bank = project.parts.get::<HavokBank>()?;
    let Some((binder, entry)) = state.file().and_then(|file| bank.file(file).ok()) else { return Ok(info) };
    info.binder = Some(binder.name.clone());
    info.file = Some(crate::bank::file_name(&entry.name).to_owned());
    info.path = Some(entry.name.to_string());
    let (doc, place, target) = match behavior_ui::target(project, view)? {
        Chosen::Elsewhere => {
            let Some((doc, id, place)) = selected_object(project, view)? else { return Ok(info) };
            (doc, Some(place), Some(Target { source: OBJECTS.to_owned(), objects: vec![id], view: Some(view.view) }))
        }
        Chosen::Nothing(doc) => (doc, None, None),
        Chosen::Entry(doc, place, target) => (doc, Some(place), Some(target)),
    };
    info.docs = vec![doc];
    info.is_unsaved = project.documents().is_unsaved(doc);
    info.target = target;
    let document = project.parts.get::<HavokDocs>()?.get(doc)?.document();
    info.class = place.and_then(|place| place.record(document)).map(|record| class_of(record.ty()).name.to_string());
    let needs_reading = binder.original(entry.uid).is_none() || unread_animations(project, view).is_some();
    info.unread = needs_reading.then_some(entry.uid);
    Ok(info)
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SearchHavokProperties {
    pub editor: HavokEditorId,
    pub view: u32,
    /// For names of fields, or for values after `val:`.
    pub text: String,
    pub exact: bool,
}

fn search(project: &mut Project, args: SearchHavokProperties) -> Result<()> {
    let SearchHavokProperties { editor, view, text, exact } = args;
    let view = HistoryId { editor: editor.id(), view };
    HavokViews::search_properties(project, view, Search { text, exact })
}

/// Reads what the rows of the shown file are compared with and refer to. When something can't be read, that is in the log and the
/// rows say so.
fn load(cx: &TaskContext, view: HistoryId) -> Result<()> {
    let (file, character) = cx
        .read(|project| Ok((project.parts.get::<HavokViews>()?.get(view)?.file(), unread_animations(project, view))))?;
    if let Some(file) = file {
        load_original(cx, file)?;
        cx.edit(|project| announce(project, view))?;
    }
    if let Some(character) = character {
        Animations::load(cx, &character)?;
        cx.edit(|project| announce(project, view))?;
    }
    Ok(())
}

fn announce(project: &Project, view: HistoryId) -> Result<()> {
    emit(project, view, ViewChange::Filter);
    Ok(())
}

/// Gives an object a name of the community, by its own name in the file.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct NameHavokObject {
    pub file: u32,
    pub object: String,
    pub name: String,
}

fn name(cx: &TaskContext, args: &NameHavokObject) -> Result<()> {
    let category = cx.read(|project| Ok(project.parts.get::<HavokBank>()?.binder_of(args.file)?.category))?;
    set_object_name(cx, category, args.file, &args.object, &args.name)?;
    // The other views show the name as well
    cx.edit(|project| {
        HavokViews::announce(project, category.editor());
        Ok(())
    })
}
