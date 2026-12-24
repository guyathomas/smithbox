//! What a payload does to the selection, and doing it (`GparamTransferService.cs`).

use std::collections::HashSet;

use sb_contract::{Description, DocId, Project, ProjectType, Result};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_scripts::gparam::Gparam;
use sb_settings::localization::Argument;
use sb_settings::{GparamFilePasteMode, GparamKeyedPasteMode, GparamValuePasteMode, Localization, Settings};
use serde::Serialize;
use ts_rs::TS;

use super::payload::{Items, Kind, Payload, Source};
use crate::gparam_core::{GparamDoc, GparamEdit, RowPlace, ValueRow};
use crate::ui::{history, GparamViews};

/// How each kind is placed. Only the one of the payload's kind counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Modes {
    pub file: GparamFilePasteMode,
    pub group: GparamKeyedPasteMode,
    pub field: GparamKeyedPasteMode,
    pub values: GparamValuePasteMode,
}

impl Modes {
    /// Those that Paste uses.
    pub fn from_settings(settings: &Settings) -> Self {
        let settings = &settings.gparam_editor;
        Self {
            file: settings.GparamEditor_Transfer_File_Mode,
            group: settings.GparamEditor_Transfer_Group_Mode,
            field: settings.GparamEditor_Transfer_Field_Mode,
            values: settings.GparamEditor_Transfer_Values_Mode,
        }
    }

    pub fn with(mut self, kind: Kind, mode: i32) -> Self {
        match kind {
            Kind::Gparam => self.file = GparamFilePasteMode(mode),
            Kind::Group => self.group = GparamKeyedPasteMode(mode),
            Kind::Field => self.field = GparamKeyedPasteMode(mode),
            Kind::Values => self.values = GparamValuePasteMode(mode),
        }
        self
    }
}

/// The selection of a view, which data is taken from and goes into.
#[derive(Clone)]
pub struct Target<'a> {
    pub doc: &'a GparamDoc,
    /// The name of the file.
    pub file: String,
    pub group: Option<u32>,
    pub field: Option<u32>,
    /// In the order of the list.
    pub rows: Vec<u32>,
}

impl<'a> Target<'a> {
    /// None without a file that is open.
    pub fn of_view(project: &'a Project, view: u32) -> Result<Option<Self>> {
        let view = project.parts.get::<GparamViews>()?.get(view)?;
        let shown = view.shown(project)?;
        Ok(shown.doc.map(|doc| Self {
            doc,
            file: doc.file.name.to_string(),
            group: shown.group.map(|(group, _)| group),
            field: shown.field.map(|(field, _)| field),
            rows: view.rows(&shown),
        }))
    }

    fn group_key(&self) -> Option<&str> {
        Some(&self.doc.group(self.group?)?.key)
    }

    fn field_key(&self) -> Option<&str> {
        Some(&self.doc.field(self.field?)?.key)
    }

    fn group_keys(&self) -> Vec<&str> {
        self.doc.groups().iter().filter_map(|group| Some(&*self.doc.group(*group)?.key)).collect()
    }

    fn field_keys(&self, group: u32) -> Vec<&str> {
        let fields = self.doc.group(group).map_or(&[][..], |group| &group.fields);
        fields.iter().filter_map(|field| Some(&*self.doc.field(*field)?.key)).collect()
    }
}

fn game(project: &Project) -> Result<ProjectType> {
    Ok(project.parts.get::<ProjectModel>()?.descriptor.project_type)
}

/// Takes something of the selection, or says what has to be selected first.
pub fn take(project: &Project, target: Option<&Target>, kind: Kind) -> Result<Result<Payload, String>> {
    let words = project.shared.get::<Localization>();
    let need = |key: &str| Ok(Err(words.get(key).to_owned()));
    let Some(target) = target else { return need("GPARAM_Transfer_Need_File") };
    let doc = target.doc;
    let items = match kind {
        Kind::Gparam => Some(Items::File(Box::new(doc.to_gparam()), doc.compression())),
        Kind::Group => target.group.and_then(|group| doc.to_param(group)).map(|group| Items::Groups(vec![group])),
        Kind::Field => target.field.and_then(|field| doc.to_field(field)).map(|field| Items::Fields(vec![field])),
        Kind::Values => target.field.and_then(|field| doc.field(field)).and_then(|field| {
            let rows: Vec<_> = target.rows.iter().filter_map(|row| doc.row(*row).cloned()).collect();
            (!rows.is_empty()).then_some(Items::Values(field.value_type, rows))
        }),
    };
    let Some(items) = items else {
        return need(match kind {
            Kind::Gparam => "GPARAM_Transfer_Need_File",
            Kind::Group => "GPARAM_Transfer_Need_Group",
            Kind::Field => "GPARAM_Transfer_Need_Field",
            Kind::Values => "GPARAM_Transfer_Need_Values",
        });
    };
    let source = Source {
        file: Some(target.file.clone()),
        group: target.group_key().filter(|_| kind != Kind::Gparam).map(str::to_owned),
        field: target.field_key().filter(|_| matches!(kind, Kind::Field | Kind::Values)).map(str::to_owned),
    };
    Ok(Ok(Payload { game: Some(game(project)?.to_string()), source, is_legacy: false, items }))
}

/// What a payload would do. Nothing is changed for it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "GparamTransferCheck")]
pub struct Check {
    /// Why it can't be applied.
    pub error: Option<String>,
    /// Something to know that doesn't stop it.
    pub warning: Option<String>,
    /// What applying it does.
    pub description: Option<String>,
    /// Asked before everything in a file is replaced.
    pub question: Option<String>,
}

pub fn check(project: &Project, payload: &Payload, target: Option<&Target>, modes: Modes) -> Result<Check> {
    let words = &project.shared.get::<Localization>();
    let game = game(project)?.to_string();
    let other = payload.game.as_ref().filter(|other| !other.is_empty() && **other != game);
    let warning = other.map(|other| words.format("GPARAM_Transfer_Warning_Other_Game", &[other, &game]));

    let need = |key: &str| Err(words.get(key).to_owned());
    let mut question = None;
    let result = match (target, &payload.items) {
        (None, _) => need("GPARAM_Transfer_Need_File"),
        (Some(target), Items::File(..)) if modes.file == GparamFilePasteMode::ReplaceAll => {
            let unknown = words.get("GPARAM_Transfer_Source_Unknown").to_owned();
            let source = payload.source.file.clone().unwrap_or(unknown);
            question = Some(words.format("GPARAM_Transfer_Confirm_Text", &[&target.file, &source]));
            Ok(words.format("GPARAM_Transfer_Describe_Gparam", &[&target.file]))
        }
        (Some(target), Items::File(file, _)) => {
            let old = target.group_keys();
            let replaced = file.params.iter().filter(|group| old.contains(&&*group.key)).count();
            let kind = Kind::Group.name(words);
            let args: [&dyn Argument; 4] = [&kind, &replaced, &(file.params.len() - replaced), &target.file];
            Ok(words.format("GPARAM_Transfer_Describe_Keyed", &args))
        }
        (Some(target), Items::Groups(groups)) => check_keyed(
            words,
            Kind::Group,
            &groups.iter().map(|group| &*group.key).collect::<Vec<_>>(),
            &target.group_keys(),
            target.group_key(),
            modes.group,
            &target.file,
        ),
        (Some(target), Items::Fields(fields)) => match (target.group, target.group_key()) {
            (Some(group), Some(key)) => check_keyed(
                words,
                Kind::Field,
                &fields.iter().map(|field| &*field.key).collect::<Vec<_>>(),
                &target.field_keys(group),
                target.field_key(),
                modes.field,
                key,
            ),
            _ => need("GPARAM_Transfer_Paste_Field_Need_Group"),
        },
        (Some(target), Items::Values(..)) => check_values(words, payload, target, modes.values),
    };
    let (error, description) = match result {
        Ok(description) => (None, Some(description)),
        Err(error) => (Some(error), None),
    };
    Ok(Check { error, warning, description, question })
}

/// Groups that go into a file, or fields into a group. Both are found by their keys.
fn check_keyed(
    words: &Localization,
    kind: Kind,
    keys: &[&str],
    existing: &[&str],
    selected: Option<&str>,
    mode: GparamKeyedPasteMode,
    into: &str,
) -> Result<String, String> {
    let kind_name = kind.name(words);
    if keys.iter().collect::<HashSet<_>>().len() != keys.len() {
        return Err(words.format("GPARAM_Transfer_Paste_Duplicate_Keys", &[&kind_name]));
    }
    let there = keys.iter().filter(|key| existing.contains(key)).count();
    let new = keys.len() - there;
    match mode {
        GparamKeyedPasteMode::AddMissing if new == 0 => {
            Err(words.format("GPARAM_Transfer_Paste_Nothing_Missing", &[&kind_name, &into]))
        }
        GparamKeyedPasteMode::AddMissing => {
            Ok(words.format("GPARAM_Transfer_Describe_Add_Missing", &[&kind_name, &new, &there, &into]))
        }
        GparamKeyedPasteMode::ReplaceSelected => {
            let need = if kind == Kind::Group { "GPARAM_Transfer_Need_Group" } else { "GPARAM_Transfer_Need_Field" };
            let selected = selected.ok_or_else(|| words.get(need).to_owned())?;
            let [key] = keys else {
                return Err(words.format("GPARAM_Transfer_Paste_Replace_Selected_One", &[&kind_name, &keys.len()]));
            };
            // It would be there twice
            if *key != selected && existing.contains(key) {
                return Err(words.format("GPARAM_Transfer_Paste_Replace_Selected_Key_Used", &[&into, &kind_name, key]));
            }
            Ok(words.format("GPARAM_Transfer_Describe_Replace_Selected", &[&selected, key, &into]))
        }
        // `MatchKey`
        _ => Ok(words.format("GPARAM_Transfer_Describe_Keyed", &[&kind_name, &there, &new, &into])),
    }
}

fn check_values(
    words: &Localization,
    payload: &Payload,
    target: &Target,
    mode: GparamValuePasteMode,
) -> Result<String, String> {
    let Items::Values(value_type, rows) = &payload.items else { return Ok(String::new()) };
    let Some((id, field)) = target.field.and_then(|id| Some((id, target.doc.field(id)?))) else {
        return Err(words.get("GPARAM_Transfer_Paste_Values_Need_Field").to_owned());
    };
    if *value_type != field.value_type {
        let args: [&dyn Argument; 3] = [&super::json::tag(*value_type), &field.key, &field.value_type.label()];
        return Err(words.format("GPARAM_Transfer_Paste_Values_Wrong_Type", &args));
    }
    let count = rows.len();
    match mode {
        GparamValuePasteMode::ReplaceSelection if target.rows.len() != count => {
            Err(words.format("GPARAM_Transfer_Paste_Values_Count_Mismatch", &[&count, &target.rows.len()]))
        }
        GparamValuePasteMode::ReplaceSelection => {
            Ok(words.format("GPARAM_Transfer_Describe_Values_Replace", &[&count, &field.key]))
        }
        GparamValuePasteMode::ReplaceById => {
            // An ID can have several values, but each at another time
            let slots: HashSet<_> = rows.iter().map(|row| (row.id, (row.time_of_day + 0.0).to_bits())).collect();
            if slots.len() != count {
                return Err(words.get("GPARAM_Transfer_Paste_Values_Duplicate_Ids").to_owned());
            }
            let ids: HashSet<_> = rows.iter().map(|row| row.id).collect();
            let old: HashSet<_> = target.doc.rows(id).map(|(_, row)| row.id).collect();
            let replaced = ids.intersection(&old).count();
            Ok(words.format("GPARAM_Transfer_Describe_Values_By_Id", &[&replaced, &(ids.len() - replaced), &field.key]))
        }
        // `InsertAfter`
        _ => Ok(match target.rows.last().and_then(|row| target.doc.row(*row)) {
            Some(last) => words.format("GPARAM_Transfer_Describe_Values_Insert", &[&count, &field.key, &last.id]),
            None => words.format("GPARAM_Transfer_Describe_Values_Append", &[&count, &field.key]),
        }),
    }
}

/// Where a payload goes, without what is borrowed from the project.
struct Into {
    doc: DocId,
    group: Option<u32>,
    field: Option<u32>,
    rows: Vec<u32>,
    group_keys: HashSet<String>,
    field_keys: HashSet<String>,
}

/// Applies a payload that passed [`check`], as one step in the history of the view.
pub fn apply(project: &mut Project, view: u32, payload: Payload, modes: Modes) -> Result<()> {
    let Some(target) = Target::of_view(project, view)? else { return Ok(()) };
    let own = |keys: Vec<&str>| keys.into_iter().map(str::to_owned).collect();
    let into = Into {
        doc: target.doc.id,
        group: target.group,
        field: target.field,
        rows: target.rows.clone(),
        group_keys: own(target.group_keys()),
        field_keys: own(target.group.map(|group| target.field_keys(group)).unwrap_or_default()),
    };
    let is_wide = !matches!(game(project)?, ProjectType::DS2 | ProjectType::DS2S);
    let words = project.shared.get::<Localization>();
    let name = words.get(match payload.items {
        Items::File(..) => "GPARAM_Action_Name_Import_File",
        Items::Groups(_) => "GPARAM_Action_Name_Import_Group",
        Items::Fields(_) => "GPARAM_Action_Name_Import_Field",
        Items::Values(..) => "GPARAM_Action_Name_Import_Value",
    });
    let name = Description::new(name.to_owned());
    project.group(history(view), name, |project| {
        let mut run = |project: &mut Project, edit: Option<GparamEdit>| -> Result<Option<u32>> {
            let Some(edit) = edit else { return Ok(None) };
            let added = edit.added().next();
            project.execute(history(view), Box::new(edit))?;
            Ok(added)
        };
        match payload.items {
            Items::File(file, _) if modes.file == GparamFilePasteMode::ReplaceAll => {
                // As the game that is edited has it, not the one that it came from
                let edit = GparamEdit::import_file(project, into.doc, Gparam { wide_strings: is_wide, ..*file })?;
                run(project, edit)?;
            }
            Items::File(file, _) => {
                for group in file.params {
                    let edit = GparamEdit::import_group(project, into.doc, group, None)?;
                    run(project, edit)?;
                }
            }
            Items::Groups(groups) => {
                for group in groups {
                    if modes.group == GparamKeyedPasteMode::AddMissing && into.group_keys.contains(&group.key) {
                        continue;
                    }
                    let replaced = into.group.filter(|_| modes.group == GparamKeyedPasteMode::ReplaceSelected);
                    let edit = GparamEdit::import_group(project, into.doc, group, replaced)?;
                    run(project, edit)?;
                }
            }
            Items::Fields(fields) => {
                let Some(group) = into.group else { return Ok(()) };
                for field in fields {
                    if modes.field == GparamKeyedPasteMode::AddMissing && into.field_keys.contains(&field.key) {
                        continue;
                    }
                    let replaced = into.field.filter(|_| modes.field == GparamKeyedPasteMode::ReplaceSelected);
                    let edit = GparamEdit::import_field(project, group, field, replaced)?;
                    run(project, edit)?;
                }
            }
            Items::Values(_, rows) => {
                let Some(field) = into.field else { return Ok(()) };
                match modes.values {
                    GparamValuePasteMode::ReplaceById => {
                        let edit = GparamEdit::replace_rows_by_id(project, field, rows)?;
                        run(project, edit)?;
                    }
                    GparamValuePasteMode::ReplaceSelection => {
                        for (row, over) in rows.into_iter().zip(into.rows) {
                            let edit = GparamEdit::import_row(project, field, row, RowPlace::Over(over))?;
                            run(project, edit)?;
                        }
                    }
                    _ => insert(project, field, rows, into.rows.last().copied(), &mut run)?,
                }
            }
        }
        Ok(())
    })?;
    Ok(())
}

/// Each goes behind the one before it, so that they stay in their order.
fn insert(
    project: &mut Project,
    field: u32,
    rows: Vec<ValueRow>,
    mut after: Option<u32>,
    run: &mut impl FnMut(&mut Project, Option<GparamEdit>) -> Result<Option<u32>>,
) -> Result<()> {
    for row in rows {
        let edit = GparamEdit::import_row(project, field, row, after.map_or(RowPlace::End, RowPlace::After))?;
        after = run(project, edit)?.or(after);
    }
    Ok(())
}
