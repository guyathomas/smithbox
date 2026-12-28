//! Edits of the names of some rows: `ParamRowNameManipulationTool.cs`, and the parts of `ParamRowOperations.cs` for
//! them.

use std::collections::HashMap;

use sb_contract::{AppError, Project, Registry, Result};
use sb_edit::Edit;
use sb_params::{parse_integer, Value};
use sb_project::project_model::{AliasType, ProjectModel};
use serde::Deserialize;
use ts_rs::TS;

use super::export::fields_of;
use super::import::name_of;
use super::{note, words, TransferReport};
use crate::assets::{Alias, FieldMeta, ParamAssets};
use crate::bank::{ParamBanks, ParamDoc};
use crate::edit_core::{FieldEdit, OfRows, ParamField, ParamViews, SetFields, HISTORY};
use crate::references::{names_for_rows, NameSource};

pub(super) fn register(r: &mut Registry) {
    r.edit("param/names/adjust", |project, args: AdjustNames| {
        let rows = rows_of(project, &args.rows)?;
        let action = adjust(project, &rows, &args.adjust)?;
        action.map(|action| project.execute(HISTORY, Box::new(action))).transpose()
    });
    r.edit("param/names/replace", |project, args: ReplaceInNames| {
        let rows = rows_of(project, &args.rows)?;
        let action = replace(project, &rows, &args.texts, &args.by)?;
        action.map(|action| project.execute(HISTORY, Box::new(action))).transpose()
    });
    r.edit("param/names/from-alias", from_alias);
    r.edit("param/names/from-reference", from_reference);
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct AdjustNames {
    #[serde(flatten)]
    pub rows: OfRows,
    pub adjust: Adjust,
}

/// What to do with a name. An empty text does nothing.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "NameAdjustment")]
pub enum Adjust {
    /// The rows have no name then.
    Clear,
    Prepend {
        text: String,
    },
    Append {
        text: String,
    },
    /// Everywhere in the name.
    Remove {
        text: String,
    },
    /// Behind so many characters. Behind all of a shorter name.
    Insert {
        text: String,
        at: usize,
    },
}

impl Adjust {
    fn apply(&self, name: &str) -> String {
        match self {
            Self::Clear => String::new(),
            Self::Prepend { text } => format!("{text}{name}"),
            Self::Append { text } => format!("{name}{text}"),
            Self::Remove { text } if text.is_empty() => name.to_owned(),
            Self::Remove { text } => name.replace(text.as_str(), ""),
            Self::Insert { text, at } => {
                let at = name.char_indices().nth(*at).map_or(name.len(), |(at, _)| at);
                format!("{}{text}{}", &name[..at], &name[at..])
            }
        }
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ReplaceInNames {
    #[serde(flatten)]
    pub rows: OfRows,
    /// Each is replaced everywhere in the name, one after the other. Empty ones are left out.
    pub texts: Vec<String>,
    pub by: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct NamesFromAlias {
    #[serde(flatten)]
    pub rows: OfRows,
    /// The path of a field that has aliases (`param/names/panel`).
    pub field: String,
    /// Put behind the name that is there, with `prefix` between them, instead of in its place.
    pub append: bool,
    pub prefix: String,
}

/// The rows that an edit is for: those given, or those that are selected.
fn rows_of(project: &mut Project, args: &OfRows) -> Result<Vec<u32>> {
    // First, or a value that is only shown counts as the old one
    project.take_back()?;
    let rows = match &args.rows {
        Some(rows) => rows.clone(),
        None => {
            let view = project.parts.get::<ParamViews>()?.get(args.view)?;
            if view.stay().is_some() {
                Vec::new()
            } else {
                view.rows().to_vec()
            }
        }
    };
    // One can have been deleted since the page asked
    let banks = project.parts.get::<ParamBanks>()?;
    Ok(rows.into_iter().filter(|row| banks.find(*row).is_some()).collect())
}

/// `None` when no name changes.
pub fn adjust(project: &Project, rows: &[u32], adjust: &Adjust) -> Result<Option<SetFields>> {
    rename(project, rows, |name| adjust.apply(name))
}

/// Replaces several texts by one, one after the other. `None` when no name changes.
pub fn replace(project: &Project, rows: &[u32], texts: &[String], by: &str) -> Result<Option<SetFields>> {
    let texts = || texts.iter().filter(|text| !text.is_empty());
    rename(project, rows, |name| texts().fold(name.to_owned(), |name, text| name.replace(text.as_str(), by)))
}

fn rename(project: &Project, rows: &[u32], new: impl Fn(&str) -> String) -> Result<Option<SetFields>> {
    let banks = project.parts.get::<ParamBanks>()?;
    let edit = |row: &u32| {
        let (doc, index) = banks.find(*row)?;
        let name = new(name_of(doc.param(), index));
        Some(FieldEdit { row: *row, field: ParamField::Name, value: Value::Text(name) })
    };
    let action = SetFields::new(project, rows.iter().filter_map(edit).collect())?;
    let doc = rows.first().and_then(|row| banks.find(*row)).map_or("", |(doc, _)| &doc.name);
    Ok(action.map(|action| action.described(super::step(&words(project), "PARAM_RowNames_Step_Edit", doc))))
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct NamesFromReference {
    #[serde(flatten)]
    pub rows: OfRows,
    pub field: String,
    /// Null sends the selected names to the referenced rows.
    pub from: Option<NameSource>,
    pub append: Option<String>,
}

fn from_reference(project: &mut Project, args: NamesFromReference) -> Result<TransferReport> {
    let rows = rows_of(project, &args.rows)?;
    let names = names_for_rows(project, &rows, &args.field, args.from, args.append.as_deref())?;
    let banks = project.parts.get::<ParamBanks>()?;
    let changed = names
        .into_iter()
        .filter_map(|(row, name)| {
            let (doc, index) = banks.find(row)?;
            (name != name_of(doc.param(), index)).then_some(FieldEdit {
                row,
                field: ParamField::Name,
                value: Value::Text(name),
            })
        })
        .collect::<Vec<_>>();
    let words = words(project);
    let count = changed.len();
    if let Some(action) = SetFields::new(project, changed)? {
        let step = super::step(&words, "PARAM_RowNames_Step_Edit", &args.field);
        project.execute(HISTORY, Box::new(action.described(step)))?;
    }
    Ok(TransferReport {
        message: words.format("PARAM_RowNames_Changed", &[&count]),
        changed: count,
        ..TransferReport::default()
    })
}

fn from_alias(project: &mut Project, args: NamesFromAlias) -> Result<TransferReport> {
    let rows = rows_of(project, &args.rows)?;
    let prefix = args.append.then_some(args.prefix.as_str());
    let (action, report) = names_from_alias(project, &rows, &args.field, prefix)?;
    if let Some(action) = action {
        project.execute(HISTORY, Box::new(action))?;
    }
    Ok(report)
}

/// Names rows after what the value of a field is called. With a prefix that name goes behind the one that is there; a
/// row without a name gets no prefix.
pub fn names_from_alias(
    project: &Project,
    rows: &[u32],
    field: &str,
    prefix: Option<&str>,
) -> Result<(Option<SetFields>, TransferReport)> {
    let words = words(project);
    let banks = project.parts.get::<ParamBanks>()?;
    let changed = |changed| TransferReport {
        message: words.format("PARAM_RowNames_Changed", &[&changed]),
        changed,
        ..TransferReport::default()
    };
    let Some(doc) = rows.first().and_then(|row| banks.doc(banks.doc_of(*row)?)) else {
        return Ok((None, changed(0)));
    };
    let aliases = Aliases::new(project, doc, field)?;
    let mut edits = Vec::new();
    let mut without = 0;
    for row in rows {
        let Some(index) = doc.index(*row) else {
            return Err(AppError::invalid("The rows are of several params"));
        };
        let Some(alias) = aliases.of(doc, index)? else {
            without += 1;
            continue;
        };
        let old = name_of(doc.param(), index);
        let name = match prefix {
            Some(prefix) if !old.is_empty() => format!("{old}{prefix}{alias}"),
            _ => alias.to_owned(),
        };
        if name != old {
            edits.push(FieldEdit { row: *row, field: ParamField::Name, value: Value::Text(name) });
        }
    }
    let mut report = changed(edits.len());
    note(&mut report.notes, &words, "PARAM_RowNames_Without_Alias", without);
    let action = SetFields::new(project, edits)?;
    let description = super::step(&words, "PARAM_RowNameManip_Action_Inherit_Name_From_Alias", field);
    Ok((action.map(|action| action.described(description)), report))
}

/// The list that has names for the values of a field. The first in the order of C#.
pub(super) fn alias_type(meta: &FieldMeta) -> Option<(AliasType, Option<&Alias>)> {
    let types = [
        (meta.character_alias, AliasType::Characters, None),
        (meta.cutscene_alias, AliasType::Cutscenes, None),
        (meta.flag_alias.is_some(), AliasType::EventFlags, meta.flag_alias.as_ref()),
        (meta.movie_alias.is_some(), AliasType::Movies, meta.movie_alias.as_ref()),
        (meta.particle_alias, AliasType::Particles, None),
        (meta.sound_alias, AliasType::Sounds, None),
    ];
    types.into_iter().find(|(is_set, ..)| *is_set).map(|(_, alias_type, alias)| (alias_type, alias))
}

/// The names for the values of one field.
struct Aliases {
    field: ParamField,
    /// Another field that must have a value for the aliases to count.
    condition: Option<(ParamField, String)>,
    names: HashMap<i64, String>,
}

impl Aliases {
    fn new(project: &Project, doc: &ParamDoc, path: &str) -> Result<Self> {
        let words = words(project);
        let fields = fields_of(doc, &words)?;
        let missing = || AppError::not_found(words.format("PARAM_CSV_Failed_to_Locate_Field", &[&path]));
        let field = *fields.get(path).ok_or_else(missing)?;
        let assets = project.parts.get::<ParamAssets>()?;
        let meta = doc.param().param_type.as_deref().and_then(|param_type| assets.meta(param_type));
        let alias = match &field {
            ParamField::Column(column) => meta.and_then(|meta| alias_type(meta.fields.get(column.field_index())?)),
            _ => None,
        };
        let none = || AppError::invalid(words.format("PARAM_RowNames_No_Aliases", &[&path]));
        let (alias_type, alias) = alias.ok_or_else(none)?;
        let condition = alias.and_then(|alias| alias.condition.as_ref());
        let condition =
            condition.and_then(|other| Some((ParamField::of(doc.param(), &other.field)?, other.value.clone())));
        let mut names = HashMap::new();
        for entry in project.parts.get::<ProjectModel>()?.aliases.list(alias_type) {
            if let Some(id) = number(alias_type, &entry.id).filter(|_| !entry.name.is_empty()) {
                names.entry(id).or_insert_with(|| entry.name.clone());
            }
        }
        Ok(Self { field, condition, names })
    }

    fn of(&self, doc: &ParamDoc, row: usize) -> Result<Option<&str>> {
        if let Some((field, value)) = &self.condition {
            if field.value(doc.param(), row)?.to_string() != *value {
                return Ok(None);
            }
        }
        let value = self.field.value(doc.param(), row)?.to_string();
        Ok(parse_integer(&value).ok().and_then(|id: i64| self.names.get(&id)).map(String::as_str))
    }
}

/// The value of a field for an alias: 1000 for `c1000`, and 806100 for `f000806100`.
fn number(alias_type: AliasType, id: &str) -> Option<i64> {
    let digits = match alias_type {
        AliasType::Characters => id.trim_start_matches('c'),
        AliasType::Particles => id.trim_start_matches('f'),
        _ => id,
    };
    parse_integer(digits).ok()
}
