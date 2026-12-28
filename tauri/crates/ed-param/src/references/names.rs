//! Names that rows take from what they refer to, or give to it (`ParamRowOperations.cs`). C# changes them without a step to
//! undo; here each command is one.

use sb_contract::{AppError, Project, Result};
use sb_edit::Edit;
use sb_params::Value;
use sb_project::project_model::{AliasType, ProjectModel};
use sb_settings::{Localization, Settings};
use serde::Deserialize;
use ts_rs::TS;

use super::resolve::{as_id, holds, FoundRow, Rows};
use super::texts::{self, RowTexts};
use crate::assets::{FieldMeta, ParamAssets};
use crate::bank::{ParamBanks, ParamDoc};
use crate::edit_core::{FieldEdit, OfView, ParamField, ParamViews, SetFields, HISTORY};
use crate::search_engine::RowRef;
use crate::ui_fields::fields::{Fields, Item};

fn is_named(name: &&str) -> bool {
    !name.trim().is_empty()
}

pub(super) fn rename(project: &mut Project, names: Vec<(u32, String)>) -> Result<()> {
    let edit = |(row, name)| FieldEdit { row, field: ParamField::Name, value: Value::Text(name) };
    if let Some(action) = SetFields::new(project, names.into_iter().map(edit).collect())? {
        project.execute(HISTORY, Box::new(action))?;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct CopyName {
    pub from: u32,
    pub to: u32,
}

/// Gives a row the name of another one, which can be in another param.
pub fn copy(project: &mut Project, args: CopyName) -> Result<()> {
    project.take_back()?;
    let banks = project.parts.get::<ParamBanks>()?;
    let row = banks.find(args.from).and_then(|(doc, index)| RowRef::new(doc, index));
    let gone = || AppError::not_found(project.shared.get::<Localization>().get("PROPS_Gone").to_owned());
    let name = row.ok_or_else(gone)?.name.unwrap_or_default().to_owned();
    rename(project, vec![(args.to, name)])
}

/// The rows that a field of a row refers to, also by a group of params.
fn referenced<'a>(rows: &Rows<'a>, row: &RowRef, field: &'a FieldMeta, value: &Value) -> Vec<FoundRow<'a>> {
    let Some(id) = as_id(value) else { return Vec::new() };
    let refs = field.refs.iter().filter(|link| holds(row, link.condition.as_ref()));
    let mut found: Vec<_> = refs.filter_map(|link| rows.find(&link.param, link.offset, id)).collect();
    let group = field.ref_group.as_ref().and_then(|name| rows.assets.field_reference_groups.get(name));
    found.extend(group.into_iter().flat_map(|group| rows.in_group(group, id)).map(|(_, found)| found));
    found
}

/// The shortcut `ParamEditor_RowList_Inherit_Referenced_Row_Name`: the active row takes the name of what its fields refer to.
/// The last one with a name wins, in the order in which the fields are shown.
pub fn inherit(project: &mut Project, args: OfView) -> Result<()> {
    project.take_back()?;
    let words = project.shared.get::<Localization>();
    let settings = project.shared.get::<Settings>();
    let banks = project.parts.get::<ParamBanks>()?;
    let assets = project.parts.get::<ParamAssets>()?;
    let rows = Rows { banks, assets, words: &words };
    let active = project.parts.get::<ParamViews>()?.get(args.view)?.active_row();
    let row = active.and_then(|row| banks.find(row)).and_then(|(doc, index)| RowRef::new(doc, index));
    let (Some(uid), Some(row)) = (active, row) else { return Ok(()) };
    let Some(def) = row.doc.param().applied_paramdef() else { return Ok(()) };
    let columns = row.doc.param().columns();
    let fields = Fields::new(assets, &settings.param_editor, &words, def, columns);
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let shown = fields.arrange(game, &vec![true; columns.len()], &[], &|_| String::new());
    let name = shown.iter().rev().find_map(|item| {
        let Item::Field { column, .. } = item else { return None };
        let field = fields.meta(*column).filter(|field| !field.refs.is_empty())?;
        let value = row.value(&ParamField::Column(columns[*column])).ok()?;
        let found = referenced(&rows, &row, field, &value);
        found.iter().rev().find_map(|found| found.row.name.filter(is_named)).map(str::to_owned)
    });
    rename(project, name.into_iter().map(|name| (uid, name)).collect())
}

/// What the row name tool takes a name from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
pub enum NameSource {
    /// The rows that the field refers to.
    Rows,
    /// The texts that the field refers to.
    Texts,
    /// The texts that the list shows after the rows. The field doesn't matter.
    RowTexts,
    /// The alias of the value of the field.
    Aliases,
}

/// The two directions of the row name tool, for the selected rows of a view.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct TakeNames {
    pub view: u32,
    /// The internal name.
    pub field: String,
    /// Null: the rows that the field refers to get the names of the selected ones.
    pub from: Option<NameSource>,
    /// Put between the name that is there and the new one, which is then added to it. Null: it is replaced.
    pub append: Option<String>,
}

pub fn take(project: &mut Project, args: TakeNames) -> Result<()> {
    project.take_back()?;
    let names = match args.from {
        Some(from) => take_names(project, args.view, &args.field, from, args.append.as_deref())?,
        None => give_names(project, args.view, &args.field, args.append.as_deref())?,
    };
    rename(project, names)
}

fn joined(old: &str, append: Option<&str>, name: &str) -> String {
    match append {
        Some(between) => format!("{old}{between}{name}"),
        None => name.to_owned(),
    }
}

/// The selected rows, with the field in each.
struct Selected<'a> {
    rows: Rows<'a>,
    field: ParamField,
    meta: &'a FieldMeta,
    selected: Vec<(u32, RowRef<'a>)>,
}

fn source<'a>(banks: &'a ParamBanks, rows: &[u32]) -> Result<Option<&'a ParamDoc>> {
    let Some(id) = rows.first().and_then(|row| banks.doc_of(*row)) else { return Ok(None) };
    if rows.iter().any(|row| banks.doc_of(*row) != Some(id)) {
        return Err(AppError::invalid("The rows are of several params"));
    }
    Ok(banks.primary.docs().find(|doc| doc.id == id))
}

impl<'a> Selected<'a> {
    fn of(project: &'a Project, words: &'a Localization, ids: &[u32], field: &str) -> Result<Option<Self>> {
        let banks = project.parts.get::<ParamBanks>()?;
        let rows = Rows { banks, assets: project.parts.get()?, words };
        let Some(doc) = source(banks, ids)? else { return Ok(None) };
        let found = ParamField::of(doc.param(), field).or_else(|| {
            // The grid disambiguates a repeated internal name with its field index.
            let param = doc.param();
            let paths = crate::ui_fields::fields::paths(param.applied_paramdef()?, param.columns());
            let index = paths.iter().position(|path| path == field)?;
            Some(ParamField::Column(param.columns()[index]))
        });
        let Some(field @ ParamField::Column(column)) = found else {
            let key = "PARAM_ProliferateRowName_Log_Failed_to_Find_Field";
            return Err(AppError::invalid(words.format(key, &[&field])));
        };
        let Some(meta) = rows.meta(doc).and_then(|meta| meta.fields.get(column.field_index())) else { return Ok(None) };
        let row = |uid: &u32| Some((*uid, RowRef::new(doc, doc.index(*uid)?)?));
        let selected = ids.iter().filter_map(row).collect();
        Ok(Some(Self { rows, field, meta, selected }))
    }
}

/// The names that the selected rows get. What has no name leaves them as they are.
pub fn take_names(
    project: &Project,
    view: u32,
    field: &str,
    from: NameSource,
    append: Option<&str>,
) -> Result<Vec<(u32, String)>> {
    let ids = project.parts.get::<ParamViews>()?.get(view)?.rows();
    names_for_rows(project, ids, field, Some(from), append)
}

/// A dialog keeps the rows it was opened for even if the list selection changes.
pub(crate) fn names_for_rows(
    project: &Project,
    ids: &[u32],
    field: &str,
    from: Option<NameSource>,
    append: Option<&str>,
) -> Result<Vec<(u32, String)>> {
    let Some(from) = from else {
        return give_to_references(project, ids, field, append);
    };
    if let NameSource::RowTexts = from {
        return texts_of_rows(project, ids, append);
    }
    let words = project.shared.get::<Localization>();
    let Some(of) = Selected::of(project, &words, ids, field)? else { return Ok(Vec::new()) };
    let model = project.parts.get::<ProjectModel>().ok();
    let mut names = Vec::new();
    for (uid, row) in &of.selected {
        let value = row.value(&of.field)?;
        let found: Vec<String> = match from {
            NameSource::Rows => {
                let found = referenced(&of.rows, row, of.meta, &value);
                found.iter().filter_map(|found| found.row.name).map(str::to_owned).collect()
            }
            NameSource::Texts => {
                let found = texts::of_field(project, of.meta, row, &value);
                found.iter().filter_map(|found| found.text()).map(str::to_owned).collect()
            }
            NameSource::RowTexts => Vec::new(),
            NameSource::Aliases => model.map(|model| aliases(model, of.meta, &value)).unwrap_or_default(),
        };
        let found = found.iter().filter(|name| is_named(&name.as_str()));
        let old = row.name.unwrap_or_default().to_owned();
        let name =
            found.fold(None, |name: Option<String>, new| Some(joined(name.as_ref().unwrap_or(&old), append, new)));
        names.extend(name.map(|name| (*uid, name)));
    }
    Ok(names)
}

fn texts_of_rows(project: &Project, ids: &[u32], append: Option<&str>) -> Result<Vec<(u32, String)>> {
    let banks = project.parts.get::<ParamBanks>()?;
    let Some(doc) = source(banks, ids)? else { return Ok(Vec::new()) };
    let texts = RowTexts::shown(project, &doc.name);
    let name = |uid: &u32| {
        let row = RowRef::new(doc, doc.index(*uid)?)?;
        let text = texts.text(row.id).filter(is_named)?;
        Some((*uid, joined(row.name.unwrap_or_default(), append, text)))
    };
    Ok(ids.iter().filter_map(name).collect())
}

/// In the order of C#, where the last one stays if they are not added to each other.
fn aliases(model: &ProjectModel, field: &FieldMeta, value: &Value) -> Vec<String> {
    let lists = [
        (field.character_alias, AliasType::Characters),
        (field.cutscene_alias, AliasType::Cutscenes),
        (field.flag_alias.is_some(), AliasType::EventFlags),
        (field.movie_alias.is_some(), AliasType::Movies),
        (field.particle_alias, AliasType::Particles),
        (field.sound_alias, AliasType::Sounds),
    ];
    let name = |list| {
        let id = match list {
            AliasType::Characters => format!("c{:04}", as_id(value)?),
            _ => value.to_string(),
        };
        model.aliases.name(list, &id).map(str::to_owned)
    };
    lists.into_iter().filter(|(has, _)| *has).filter_map(|(_, list)| name(list)).collect()
}

/// The names that the rows which the field refers to get from the selected ones, as far as those have one.
pub fn give_names(project: &Project, view: u32, field: &str, append: Option<&str>) -> Result<Vec<(u32, String)>> {
    let ids = project.parts.get::<ParamViews>()?.get(view)?.rows();
    give_to_references(project, ids, field, append)
}

fn give_to_references(project: &Project, ids: &[u32], field: &str, append: Option<&str>) -> Result<Vec<(u32, String)>> {
    let words = project.shared.get::<Localization>();
    let Some(of) = Selected::of(project, &words, ids, field)? else { return Ok(Vec::new()) };
    let mut names: indexmap::IndexMap<u32, String> = indexmap::IndexMap::new();
    for (_, row) in &of.selected {
        let Some(own) = row.name.filter(is_named) else { continue };
        for found in referenced(&of.rows, row, of.meta, &row.value(&of.field)?) {
            let name = names.entry(found.uid()).or_insert_with(|| found.row.name.unwrap_or_default().to_owned());
            *name = joined(name, append, own);
        }
    }
    Ok(names.into_iter().collect())
}
