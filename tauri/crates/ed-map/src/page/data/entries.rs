//! The entries of a type as a table (`MsbEntryView.cs`).

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection, VanillaStatus};
use sb_contract::{AppError, DocId, ListRow, ListSource, Project, Result};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use sb_fields::Object;
use sb_maps::meta::MapData;
use sb_maps::query_core::{field_at, parse_numbers, value_text, EditStep, FieldKind, Random, SkipReason};
use sb_maps::read::entity_id;
use sb_msb::MsbEntry;
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::super::{args, contents, Lists};
use super::categories::{listed, objects, rows, Choice, Row};
use super::checked::{problems, Problems, Uses};
use super::columns::{cell_text, columns, sample_fields, Column, FieldOfSample};
use crate::actions::{classes, set_fields};
use crate::check_search::{is_compared, vanilla_status, Severity};
use crate::entities::Places;
use crate::session::{EntityKind, MapView, MapViews, NewValue, OpenMap};

/// Names in the tip of an entry's uses.
const SHOWN_USES: usize = 10;

/// `map/data/entries` with [`OfEntries`]: the entries of a type. Cells: the place in the list of the type, the name, the
/// community name, `Error` or `Warning`, how many problems, those one by line, how many objects refer to it, their names
/// one by line, the entity ID, and then the fields of [`DataInfo::columns`]. An entry that is no object has no number of uses.
pub(super) struct Entries;

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "OfMapData")]
struct OfEntries {
    view: u32,
    #[serde(flatten)]
    choice: Choice,
    text: String,
    exact: bool,
    /// `index`, `name`, `alias`, `issues`, `uses`, or the path of a field.
    sort: String,
    descending: bool,
    only_issues: bool,
    /// Those that aren't as in the game.
    only_changed: bool,
}

#[derive(Clone, Copy)]
enum Entry<'a> {
    Object(&'a dyn Object),
    /// Not an object of the map, so there is nothing to select or edit.
    Listed(&'a dyn MsbEntry),
}

impl<'a> Entry<'a> {
    fn fields(self) -> &'a dyn Object {
        match self {
            Self::Object(object) => object,
            Self::Listed(entry) => entry,
        }
    }
}

/// The entries of one type in the order of the map.
struct Table<'a> {
    project: &'a Project,
    settings: Arc<Settings>,
    map: &'a OpenMap,
    view: &'a MapView,
    row: Row,
    entries: Vec<(u32, Entry<'a>)>,
}

impl<'a> Table<'a> {
    /// `None` when the view shows no open map, or no type is chosen.
    fn new(project: &'a Project, view: u32, choice: &Choice) -> Result<Option<Self>> {
        let Some(map) = contents::shown(project, view)? else { return Ok(None) };
        let Some(row) = choice.row(&rows(project.parts.get::<ProjectModel>()?)) else { return Ok(None) };
        let is_of_type = |object: &dyn Object| *object.object_type().name == *row.type_name;
        let entries = if row.is_objects() {
            objects(map)
                .filter(|(_, object)| is_of_type(*object))
                .map(|(id, object)| (id, Entry::Object(object)))
                .collect()
        } else {
            let lists = project.parts.get::<Lists>()?;
            let entries = listed(map, row.category).filter(|(_, entry)| is_of_type(*entry));
            let numbered = entries.map(|(index, entry)| {
                (lists.listed.id(project, &(map.id().0, row.category, index)), Entry::Listed(entry))
            });
            numbered.collect()
        };
        let view = project.parts.get::<MapViews>()?.get(view)?;
        Ok(Some(Self { project, settings: project.shared.get(), map, view, row, entries }))
    }

    fn sample(&self) -> Option<&'a dyn Object> {
        self.entries.first().map(|(_, entry)| entry.fields())
    }

    fn columns(&self) -> Vec<String> {
        columns(&self.settings, self.row.type_name, self.sample())
    }

    /// The name in the file, or what stands for it.
    fn name(&self, places: &Places, id: u32, entry: Entry) -> String {
        match entry {
            Entry::Object(_) => places.shown_name(id),
            Entry::Listed(entry) => entry.name().to_owned(),
        }
    }

    /// The name that the community gave it.
    fn alias(&self, name: &str) -> &'a str {
        let data = self.project.parts.get::<MapData>().ok();
        data.and_then(|data| data.object_names.get(self.map.name(), name)).unwrap_or_default()
    }

    /// The rows that the search and the buttons leave, sorted.
    fn found(&self, of: &OfEntries, problems: &Problems) -> Vec<u32> {
        let places = Places::of(self.project, self.map);
        let filter = Filter::parse(&of.text, of.exact);
        let is_shown = |(id, entry): &(u32, Entry)| {
            if of.only_issues && problems.severity(*id).is_none() {
                return false;
            }
            let status = || vanilla_status(self.project, self.map, *id);
            if of.only_changed && !matches!(status(), VanillaStatus::Modified | VanillaStatus::Added) {
                return false;
            }
            let name = self.name(&places, *id, *entry);
            filter.matches(&Candidate::new(&name).alias(self.alias(&name)))
        };
        let shown = self.entries.iter().filter(|entry| is_shown(entry));
        let mut rows: Vec<u32> = if of.sort == "index" {
            shown.map(|(id, _)| *id).collect()
        } else {
            let uses = Uses::new(self.map);
            let key = |(id, entry): &(u32, Entry)| {
                let name = || self.name(&places, *id, *entry);
                SortKey::new(match of.sort.as_str() {
                    "name" => name(),
                    "alias" => self.alias(&name()).to_owned(),
                    // As numbers, with errors above warnings
                    "issues" => {
                        problems.severity(*id).map_or(0, |worst| 1 + u8::from(worst == Severity::Error)).to_string()
                    }
                    "uses" => match entry {
                        Entry::Object(_) => uses.of(self.map, *id).len().to_string(),
                        Entry::Listed(_) => String::new(),
                    },
                    path => cell_text(entry.fields(), path),
                })
            };
            let mut keyed: Vec<_> = shown.map(|entry| (key(entry), entry.0)).collect();
            keyed.sort_by(|a, b| a.0.compare(&b.0));
            keyed.into_iter().map(|(_, id)| id).collect()
        };
        if of.descending {
            rows.reverse();
        }
        rows
    }
}

/// What a column is sorted by: numbers, then texts, then nothing.
struct SortKey {
    text: String,
    numbers: Option<Vec<f64>>,
}

impl SortKey {
    fn new(text: String) -> Self {
        Self { numbers: parse_numbers(&text), text: text.to_uppercase() }
    }

    fn rank(&self) -> u8 {
        match self.numbers {
            Some(_) => 0,
            None if !self.text.is_empty() => 1,
            None => 2,
        }
    }

    fn compare(&self, other: &Self) -> Ordering {
        let (Some(a), Some(b)) = (&self.numbers, &other.numbers) else {
            return self.rank().cmp(&other.rank()).then_with(|| self.text.cmp(&other.text));
        };
        // What isn't a number is before all others, as in .NET
        let compare = |(a, b): (&f64, &f64)| a.partial_cmp(b).unwrap_or_else(|| b.is_nan().cmp(&a.is_nan()));
        let first = a.iter().zip(b).map(compare).find(|order| order.is_ne());
        first.unwrap_or_else(|| a.len().cmp(&b.len()))
    }
}

/// One by line, and how many more there are.
fn lines(words: &Localization, mut names: Vec<String>, count: usize) -> String {
    if count > names.len() {
        names.push(words.format("MAPDAT_More", &[&(count - names.len())]));
    }
    names.join("\n")
}

impl ListSource for Entries {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let of: OfEntries = args(of)?;
        let Some(table) = Table::new(project, of.view, &of.choice)? else { return Ok(ListContent::default()) };
        let problems = problems(project, table.map, true)?;
        Ok(ListContent { rows: table.found(&of, &problems), docs: table.map.docs().collect() })
    }

    fn rows(&self, project: &Project, of: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let of: OfEntries = args(of)?;
        let Some(table) = Table::new(project, of.view, &of.choice)? else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let map = table.map;
        let (problems, uses, places) = (problems(project, map, false)?, Uses::new(map), Places::of(project, map));
        let words = project.shared.get::<Localization>();
        let columns = table.columns();
        let positions: HashMap<u32, usize> = table.entries.iter().enumerate().map(|(at, (id, _))| (*id, at)).collect();
        let active = table.view.objects().last().copied();
        let row = |id: &u32| {
            let Some(at) = positions.get(id).copied() else { return ListRow::gone(*id) };
            let (id, entry) = table.entries[at];
            let name = table.name(&places, id, entry);
            let alias = table.alias(&name).to_owned();
            let found: Vec<_> = problems.of(id).map(|problem| super::overview::line(&words, problem)).collect();
            let severity = problems.severity(id).map(|worst| format!("{worst:?}")).unwrap_or_default();
            let mut cells = vec![at.to_string(), name, alias, severity, found.len().to_string(), found.join("\n")];
            cells.extend(match entry {
                Entry::Object(_) => {
                    let users = uses.of(map, id);
                    let names = users.iter().take(SHOWN_USES).map(|user| places.shown_name(*user)).collect();
                    [users.len().to_string(), lines(&words, names, users.len())]
                }
                Entry::Listed(_) => Default::default(),
            });
            let id_of = |object| entity_id(object).map(|id| id.to_string()).unwrap_or_default();
            cells.push(id_of(entry.fields()));
            cells.extend(columns.iter().map(|path| cell_text(entry.fields(), path)));
            ListRow {
                selected: table.view.is_selected(id),
                active: active == Some(id),
                vanilla: match table.settings.map_editor.MapEditor_Vanilla_Highlight {
                    true => vanilla_status(project, map, id),
                    false => VanillaStatus::None,
                },
                ..ListRow::new(id, cells)
            }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let view = args::<OfEntries>(of)?.view;
        let Some(map) = contents::shown(project, view)? else { return Ok(()) };
        let mut objects = selection.ids;
        objects.retain(|id| map.entity(*id).is_ok());
        // The last one is where the keys go on
        if let Some(at) = objects.iter().position(|object| Some(*object) == selection.active) {
            let active = objects.remove(at);
            objects.push(active);
        }
        MapViews::update(project, view, |view| view.select(&objects, selection.mode))
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfMapDataType")]
pub(super) struct OfType {
    view: u32,
    #[serde(flatten)]
    #[ts(flatten)]
    choice: Choice,
}

/// The table of the chosen type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapDataInfo")]
pub struct DataInfo {
    pub map: DocId,
    /// The C# name of the type. The setting with the columns has it.
    pub type_name: String,
    /// Whether its entries can be selected and edited.
    pub is_objects: bool,
    /// For `map/object/create`, when a new one can be made.
    pub create: Option<NewEntry>,
    pub columns: Vec<Column>,
    /// Whether the user chose the columns.
    pub is_custom: bool,
    /// The name of the first entry. Null without one.
    pub sample: Option<String>,
    pub count: u32,
    /// Whether the game's own map was read, which [`OfEntries::only_changed`] needs.
    pub is_compared: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapDataNew")]
pub struct NewEntry {
    pub kind: EntityKind,
    pub class: String,
}

/// Null when no type is chosen.
pub(super) fn info(project: &Project, of: OfType) -> Result<Option<DataInfo>> {
    let Some(table) = Table::new(project, of.view, &of.choice)? else { return Ok(None) };
    let class = table.row.class();
    let kind = table.row.kind().filter(|kind| classes(table.map, *kind).contains(&class));
    let places = Places::of(project, table.map);
    let custom = &table.settings.map_editor.MapDataEditor_EntryView_Columns;
    Ok(Some(DataInfo {
        map: table.map.id(),
        type_name: table.row.type_name.to_owned(),
        is_objects: table.row.is_objects(),
        create: kind.map(|kind| NewEntry { kind, class: class.to_owned() }),
        columns: table.columns().into_iter().map(Column::new).collect(),
        is_custom: custom.contains_key(table.row.type_name),
        sample: table.entries.first().map(|(id, entry)| table.name(&places, *id, *entry)),
        count: table.entries.len() as u32,
        is_compared: is_compared(project, table.map),
    }))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfMapDataFields")]
pub(super) struct OfFields {
    #[serde(flatten)]
    #[ts(flatten)]
    of: OfType,
    text: String,
    exact: bool,
}

/// The fields of the first entry that a search finds by path or name.
pub(super) fn fields_of_sample(project: &Project, of: OfFields) -> Result<Vec<FieldOfSample>> {
    let table = Table::new(project, of.of.view, &of.of.choice)?;
    let Some(sample) = table.and_then(|table| table.sample()) else { return Ok(Vec::new()) };
    let mut fields = match project.parts.get::<MapData>() {
        Ok(data) => sample_fields(sample, &*data.meta),
        Err(_) => sample_fields(sample, &()),
    };
    let filter = Filter::parse(&of.text, of.exact);
    fields
        .retain(|field| filter.matches(&Candidate::new(&field.path).alias(field.name.as_deref().unwrap_or_default())));
    Ok(fields)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfMapDataValue")]
pub(super) struct OfValue {
    object: u32,
    path: String,
}

/// The whole value of a field as the text to edit, with an enum as its number. Null when it can't be edited in a cell.
pub(super) fn value(project: &Project, of: OfValue) -> Result<Option<String>> {
    let map = project.parts.get::<crate::session::MapSession>()?.map_of(of.object)?;
    let field = map.fields(of.object).and_then(|fields| field_at(fields, &of.path, &()));
    let field = field.filter(|field| FieldKind::of(&field.info.ty) != FieldKind::Unsupported);
    Ok(field.map(|field| value_text(&field.value)))
}

/// Sets a field from the text of a cell: on all selected entries of the type if the cell is of one of them.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SetMapData")]
pub(super) struct Set {
    #[serde(flatten)]
    #[ts(flatten)]
    of: OfType,
    object: u32,
    path: String,
    text: String,
}

/// Why an entry wasn't changed, or null when all were.
pub(super) fn set(project: &mut Project, args: Set) -> Result<Option<String>> {
    project.take_back()?;
    let none = || AppError::not_found("The view shows no entries");
    let table = Table::new(project, args.of.view, &args.of.choice)?.ok_or_else(none)?;
    let is_several = table.view.is_selected(args.object);
    let is_target = |id: u32| id == args.object || is_several && table.view.is_selected(id);
    let step = EditStep { field: args.path.clone(), value: args.text, ..EditStep::default() };
    let mut refused: Option<SkipReason> = None;
    let mut values = Vec::new();
    for (id, entry) in &table.entries {
        let Entry::Object(fields) = entry else { continue };
        if !is_target(*id) {
            continue;
        }
        let field = field_at(*fields, &args.path, &());
        let field = field.filter(|field| FieldKind::of(&field.info.ty) != FieldKind::Unsupported);
        let Some(field) = field else { continue };
        match step.apply(&field.info.ty, &field.value, &mut Random::new()) {
            Ok(value) => values.push(NewValue { object: *id, path: args.path.parse()?, value }),
            Err(reason) => refused = refused.or(Some(reason)),
        }
    }
    if let Some(step) = set_fields(project, values)? {
        step.run(project)?;
    }
    let refused = refused.map(|reason| reason.text(&sb_core::app_host::text(&project.shared)));
    let words = project.shared.get::<Localization>();
    Ok(refused.map(|reason| words.format("MAPDAT_Not_Set", &[&args.path, &reason])))
}
