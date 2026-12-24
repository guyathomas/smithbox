//! What the page shows beside the rows of its lists.

use sb_contract::{DocId, Project, Registry, Result, Widget};
use sb_core::props;
use sb_fields::Value as FieldValue;
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::values::{to_text, Style};
use super::views::{GparamViews, Search, Searched, Shown};
use crate::gparam_core::{is_in_project, GparamAnnotations, GparamDoc};

pub fn register(r: &mut Registry) {
    r.query("gparam/views", |project, (): ()| {
        let views = project.parts.get::<GparamViews>()?;
        Ok(OpenGparamViews { views: views.open_views().map(|(view, _)| view).collect(), active: views.active() })
    });
    r.query("gparam/view", panel);
    r.query("gparam/files/status-version", |project, (): ()| {
        Ok(project.parts.get::<ProjectModel>()?.files.status_version())
    });
    r.query("gparam/field/info", info);
    r.query("gparam/value/text", |project, args: OfView| {
        let shown = project.parts.get::<GparamViews>()?.get(args.view)?;
        let there = shown.shown(project)?;
        let row = shown.active(&there).zip(there.doc).and_then(|(row, doc)| doc.row(row));
        Ok(row.map(|row| to_text(&row.value)))
    });
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfGparamView")]
pub struct OfView {
    pub view: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct OpenGparamViews {
    pub views: Vec<u32>,
    pub active: u32,
}

/// What a view shows. It changes with every `view-changed` of the view, with its `docs` and with the settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GparamPanel {
    pub file: Option<GparamFileInfo>,
    /// Null while the file isn't open. Then `gparam/view/open-file` reads it, unless there is an `error`.
    pub doc: Option<DocId>,
    pub error: Option<String>,
    pub group: Option<GparamPlace>,
    pub field: Option<GparamPlace>,
    /// The selected values of the field, in their order.
    pub rows: Vec<u32>,
    pub active: Option<u32>,
    pub has_time_of_day: bool,
    pub searches: GparamSearches,
    /// Whether files come in two kinds, loose and in binders, so that a setting says which ones the list has.
    pub has_binders: bool,
    pub duplicate_offset: i32,
    pub docs: Vec<DocId>,
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GparamFileInfo {
    /// Its row in the list of files.
    pub row: u32,
    pub name: String,
    pub path: String,
    /// Whether the project has a copy of its own, which can be deleted.
    pub is_in_project: bool,
    /// Whether the game has the file, so that it stays in the list after that.
    pub is_in_game: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct GparamPlace {
    pub id: u32,
    pub key: String,
    /// As the user sees it.
    pub name: String,
    /// How many fields the group has, or how many values the field has.
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct GparamSearches {
    pub files: Search,
    pub groups: Search,
    pub fields: Search,
    pub values: Search,
}

fn panel(project: &Project, args: OfView) -> Result<GparamPanel> {
    let views = project.parts.get::<GparamViews>()?;
    let view = views.get(args.view)?;
    let shown = view.shown(project)?;
    let annotations = project.parts.get::<GparamAnnotations>()?;
    let settings = project.shared.get::<Settings>();
    let language = &settings.gparam_editor.GparamEditor_Annotation_Language;
    let model = project.parts.get::<ProjectModel>()?;
    let files = &model.files;
    let file = view.file().map(|path| GparamFileInfo {
        row: views.file_id(project, path),
        name: super::views::name_of(project, path),
        path: path.as_str().to_owned(),
        is_in_project: is_in_project(project, path),
        is_in_game: files.vanilla().exists(path),
    });
    let group = shown.group.map(|(id, group)| GparamPlace {
        id,
        key: group.key.clone(),
        name: annotations.group_name(language, &group.key).to_owned(),
        count: group.fields.len(),
    });
    let field = shown.field.zip(shown.group).map(|((id, field), (_, group))| GparamPlace {
        id,
        key: field.key.clone(),
        name: annotations.field_name(language, &group.key, &field.key).to_owned(),
        count: field.rows.len(),
    });
    Ok(GparamPanel {
        file,
        doc: shown.doc.map(|doc| doc.id),
        error: view.failed().map(str::to_owned),
        group,
        field,
        rows: view.rows(&shown),
        active: view.active(&shown),
        has_time_of_day: shown.doc.is_some_and(GparamDoc::has_time_of_day),
        searches: GparamSearches {
            files: view.search(Searched::Files),
            groups: view.search(Searched::Groups),
            fields: view.search(Searched::Fields),
            values: view.search(Searched::Values),
        },
        has_binders: model.descriptor.project_type == super::views::BB,
        duplicate_offset: view.duplicate_offset,
        docs: shown.doc.iter().map(|doc| doc.id).collect(),
        version: project.version(),
    })
}

/// About the field that a view shows: the information column, how its values are edited, and what Duplicate starts with.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GparamFieldInfo {
    pub field: u32,
    /// The type of its values, such as `Float`.
    pub type_name: String,
    pub description: String,
    pub options: Vec<GparamOption>,
    pub widget: Widget,
    /// For the active row. Null when there is none.
    pub duplicate: Option<GparamDuplicate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct GparamOption {
    pub value: String,
    /// Empty when it has none in the language of the annotations.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GparamDuplicate {
    /// The next free ID at the time of the row.
    pub id: i32,
    /// As text. Null in a file without one.
    pub time_of_day: Option<String>,
}

fn info(project: &Project, args: OfView) -> Result<Option<GparamFieldInfo>> {
    let view = project.parts.get::<GparamViews>()?.get(args.view)?;
    let shown = view.shown(project)?;
    let Shown { doc: Some(doc), group: Some((_, group)), field: Some((id, field)) } = shown else { return Ok(None) };
    let annotations = project.parts.get::<GparamAnnotations>()?;
    let settings = project.shared.get::<Settings>();
    let language = &settings.gparam_editor.GparamEditor_Annotation_Language;
    let note = annotations.field(language, &group.key, &field.key);
    let options = note.and_then(|note| annotations.find_enum(&note.r#enum)).map(|names| &names.options[..]);
    let options = options
        .unwrap_or_default()
        .iter()
        .map(|option| GparamOption { value: option.key.clone(), name: option.name(language).to_owned() });
    let duplicate = view.active(&shown).and_then(|row| doc.row(row)).map(|row| GparamDuplicate {
        id: doc.slots(id, None).next_free(row.id, row.time_of_day),
        time_of_day: doc.has_time_of_day().then(|| props::format(&FieldValue::F32(row.time_of_day))),
    });
    Ok(Some(GparamFieldInfo {
        field: id,
        type_name: field.value_type.label().to_owned(),
        description: note.map(|note| note.description.clone()).unwrap_or_default(),
        options: options.collect(),
        widget: Style::of(project, group, field)?.widget(field.value_type),
        duplicate,
    }))
}
