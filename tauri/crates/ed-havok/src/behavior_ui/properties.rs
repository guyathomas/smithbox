//! The properties of an event or a variable: its name, and what the graph has for it in other lists.

use std::sync::Arc;

use sb_contract::props::Choice;
use sb_contract::{
    Action, AppError, Decoration, DocId, Project, PropertyEdit, PropertyProvider, PropertyRow, Registry, Result,
    Target, Widget,
};
use sb_settings::Localization;

use super::index_of;
use crate::bank::HavokBank;
use crate::behavior_core::{Behavior, Symbols};
use crate::doc_model::{gone, HavokDoc, HavokDocs, IndexRole, Place};
use crate::editor_ui::HavokViews;
use crate::properties_ui::{object_action, object_options, object_rows};
use crate::scripts::naming;

pub(super) const NAMES: &str = "behavior/name";

pub(super) fn register(r: &mut Registry) {
    r.provider(NAMES, Arc::new(NameProperties));
}

/// The target is the name in its list, by an id from `PartIds`. The fields of an object that belongs to it have the path of its
/// group before their own: `info.m_type`.
struct NameProperties;

const NAME: &str = "name";
const INDEX: &str = "index";

struct Named<'a> {
    doc: &'a HavokDoc,
    symbols: Arc<Symbols>,
    place: Place,
    index: i32,
    role: IndexRole,
}

impl<'a> Named<'a> {
    fn of(project: &'a Project, target: &Target) -> Result<Self> {
        let [id] = target.objects[..] else { return Err(AppError::invalid("Names can't be edited together")) };
        let docs = project.parts.get::<HavokDocs>()?;
        let (doc, place) = project.parts.get::<HavokViews>()?.parts.find(docs, id).ok_or_else(gone)?;
        let symbols = Symbols::of(doc).ok_or_else(gone)?;
        let document = doc.document();
        let is_in = |field: &str| {
            let names = symbols.string_data.field(document, field);
            place.exists(document) && place.split_last().map(|(list, _)| list) == names
        };
        let role = match (is_in("eventNames"), is_in("variableNames")) {
            (true, _) => IndexRole::Event,
            (_, true) => IndexRole::Variable,
            _ => return Err(gone()),
        };
        let index = index_of(&place).ok_or_else(gone)?;
        Ok(Self { doc, symbols, place, index, role })
    }

    fn behavior(&self) -> Behavior<'_> {
        Behavior::new(self.doc.document(), &self.symbols)
    }

    fn event_info(&self) -> Option<Place> {
        let document = self.doc.document();
        let infos = self.symbols.graph_data.as_ref()?.field(document, "eventInfos")?;
        infos.item(usize::try_from(self.index).ok()?).target(document)
    }

    /// What the graph has for it: the path, the key of the label and that of the tip, and the object.
    fn groups(&self) -> Vec<(&'static str, &'static str, Option<&'static str>, Place)> {
        let behavior = self.behavior();
        let groups = match self.role {
            IndexRole::Event => {
                vec![("info", "HAVOK_EventView_Info", Some("HAVOK_EventView_Info_TT"), self.event_info())]
            }
            _ => vec![
                ("info", "HAVOK_VariableView_Info", None, behavior.variable_info(self.index)),
                ("bounds", "HAVOK_VariableView_Bounds", None, behavior.variable_bounds(self.index)),
                (
                    "value",
                    "HAVOK_VariableView_Initial_Value",
                    Some("HAVOK_VariableView_Initial_Value_TT"),
                    behavior.variable_value(self.index),
                ),
            ],
        };
        groups.into_iter().filter_map(|(path, label, tip, place)| Some((path, label, tip, place?))).collect()
    }
}

impl PropertyProvider for NameProperties {
    fn rows(&self, project: &Project, target: &Target, open: &[String]) -> Result<Vec<PropertyRow>> {
        let named = Named::of(project, target)?;
        let words = project.shared.get::<Localization>();
        let behavior = named.behavior();
        let is_event = named.role == IndexRole::Event;
        let names = behavior.names(named.role).unwrap_or_default();
        let name = names.get(named.index).unwrap_or_default();
        let label = words.get(if is_event { "HAVOK_EventView_Name" } else { "HAVOK_VariableView_Name" });
        let mut row = PropertyRow {
            path: NAME.to_owned(),
            help: match is_event {
                true => {
                    let file =
                        project.parts.get::<HavokBank>().ok().and_then(|bank| Some(bank.file_of(named.doc.id)?.1.uid));
                    let scripts = file.map(|file| naming(project, file, name)).unwrap_or_default();
                    let scripts: Vec<_> = scripts.into_iter().map(|(script, _)| script).collect();
                    let warning = match scripts.is_empty() {
                        true => words.get("HAVOK_EventView_Rename_Warning_TT").to_owned(),
                        false => words.format("HAVOK_BehaviorScripts_Rename_TT", &[&scripts.join(", ")]),
                    };
                    format!("{}\n\n{warning}", words.get("HAVOK_EventView_Name_TT"))
                }
                false => words.format("HAVOK_VariableView_Name_TT", &[&named.index]),
            },
            ..PropertyRow::new(label.to_owned(), Widget::Text { multiline: false }, name)
        };
        if is_event && names.iter().filter(|other| *other == name).count() > 1 {
            let text = words.get("HAVOK_EventView_Duplicate_TT").to_owned();
            row.decorations.push(Decoration::Warning { text, tip: None });
        }
        let index = PropertyRow {
            path: INDEX.to_owned(),
            help: words.get("HAVOK_EventView_Index_TT").to_owned(),
            read_only: true,
            ..PropertyRow::new(
                words.get("HAVOK_EventView_Index").to_owned(),
                Widget::Text { multiline: false },
                named.index.to_string(),
            )
        };
        let mut rows = vec![row];
        // The number of a variable is in the tip of its name, as in C#
        rows.extend(is_event.then_some(index));
        for (path, label, tip, place) in named.groups() {
            let label = words.get(label).to_owned();
            let mut group = group(project, (named.doc, &place), target.view, path, label, open)?;
            group[0].help = tip.map(|tip| words.get(tip).to_owned()).unwrap_or_default();
            rows.extend(group);
        }
        Ok(rows)
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let named = Named::of(project, target)?;
        let (object, path) = if edit.path() == NAME {
            if let PropertyEdit::Revert { .. } = edit {
                // The name with the same number in the game's file can be that of another event
                return Err(AppError::refused(project.shared.get::<Localization>().get("PROPS_No_Vanilla")));
            }
            let path = named.place.path(named.doc.document()).ok_or_else(gone)?;
            (Place::from(named.place.object), path)
        } else {
            let unknown = || AppError::not_found(format!("There is no field \"{}\"", edit.path()));
            let (group, path) = edit.path().split_once('.').ok_or_else(unknown)?;
            let found = named.groups().into_iter().find(|(name, ..)| *name == group).ok_or_else(unknown)?;
            (found.3, path.to_owned())
        };
        object_action(project, named.doc, &object, &at_path(edit, path))
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        Ok(vec![Named::of(project, target)?.doc.id])
    }

    fn options(&self, project: &Project, name: &str) -> Result<Vec<Choice>> {
        object_options(project, name)
    }
}

/// The fields of an object below a row of its own, with the path of that before theirs. Being in `open` closes it.
pub(super) fn group(
    project: &Project,
    (doc, place): (&HavokDoc, &Place),
    view: Option<u32>,
    path: &str,
    label: String,
    open: &[String],
) -> Result<Vec<PropertyRow>> {
    let inside = open.iter().filter_map(|open| open.strip_prefix(path)?.strip_prefix('.'));
    let fields = object_rows(project, doc, place, view, &inside.map(str::to_owned).collect::<Vec<_>>())?;
    let mut rows = vec![PropertyRow {
        path: path.to_owned(),
        children: fields.iter().filter(|row| row.depth == 0).count() as u32,
        read_only: true,
        ..PropertyRow::new(label, Widget::Group, "")
    }];
    if !open.iter().any(|open| open == path) {
        rows.extend(fields.into_iter().map(|row| PropertyRow {
            path: format!("{path}.{}", row.path),
            depth: row.depth.saturating_add(1),
            ..row
        }));
    }
    Ok(rows)
}

/// The same edit of another path.
pub(super) fn at_path(edit: &PropertyEdit, new: String) -> PropertyEdit {
    let mut edit = edit.clone();
    match &mut edit {
        PropertyEdit::Set { path, .. }
        | PropertyEdit::Step { path, .. }
        | PropertyEdit::Insert { path, .. }
        | PropertyEdit::Remove { path, .. }
        | PropertyEdit::Revert { path } => *path = new,
    }
    edit
}
