use std::cmp::Ordering;
use std::collections::HashMap;

use sb_contract::{AppError, Changes, DocId, Project, Result, VanillaStatus};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use sb_fields::{FieldPath, Object, Step, Value};
use sb_maps::query_core::{field_at, parse_numbers, value_text, EditStep, FieldKind, Operator, Random};
use sb_maps::read::entries;
use sb_params::format_f32_short;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{ids, listed, of_view, overview, DataClass};
use crate::actions::{can_set, set_fields};
use crate::check_search::{vanilla_status, Problem, Severity};
use crate::entities::{Places, References, Role};
use crate::placement_rules::variations::{RANDOM_APPEAR, VARIATION};
use crate::session::{EntityKind, MapViews, NewValue, OpenMap};

const DEFAULTS: [&str; 11] = [
    "ModelName",
    "EntityID",
    "EntityData.EntityID",
    "Common_EntityID",
    "NPCParamID",
    "ThinkParamID",
    "TreasurePartName",
    "ItemLotID",
    "PartName",
    "RegionName",
    "Position",
];

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct TableOf {
    view: u32,
    map: DocId,
    class: DataClass,
    text: String,
    exact: bool,
    issues: bool,
    changed: bool,
    /// Empty for the file order. A path, or #name, #alias, #issues or #used.
    sort: String,
    descending: bool,
    start: u32,
    count: u32,
    /// If still present, return the page with this object.
    follow: Option<u32>,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct DataTable {
    key: String,
    columns: Vec<String>,
    available: Vec<String>,
    rows: Vec<DataRow>,
    selected: Vec<u32>,
    total: u32,
    start: u32,
    custom: bool,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct DataRow {
    object: Option<u32>,
    index: u32,
    name: String,
    alias: String,
    entity_id: Option<String>,
    issues: Vec<String>,
    error: bool,
    used_by: u32,
    status: VanillaStatus,
    cells: Vec<DataCell>,
}

#[derive(Debug, Serialize, TS)]
struct DataCell {
    value: String,
    editable: bool,
}

fn default_columns(object: &dyn Object) -> Vec<String> {
    let has = |path: &&str| sb_fields::get(object, path).is_ok();
    DEFAULTS
        .into_iter()
        .filter(has)
        .take(4)
        .chain([VARIATION, RANDOM_APPEAR].into_iter().filter(has))
        .map(str::to_owned)
        .collect()
}

/// The read-only cells use the C# display precision. Editable inputs must retain every digit.
fn cell_text(value: &Value) -> String {
    let short = |numbers: &[f32]| numbers.iter().map(|n| format_f32_short(*n, 3)).collect::<Vec<_>>().join(", ");
    match value {
        Value::F32(v) => short(&[*v]),
        Value::Vector2(v) => short(&[v.x, v.y]),
        Value::Vector3(v) => short(&[v.x, v.y, v.z]),
        Value::Vector4(v) => short(&[v.x, v.y, v.z, v.w]),
        _ => value_text(value),
    }
}

fn editable(map: &OpenMap, id: u32, path: &FieldPath) -> bool {
    let Ok(entity) = map.entity(id) else { return false };
    if !super::ORDER.contains(&entity.kind()) {
        return false;
    }
    if let Some(Step::Field(name)) = path.steps().first() {
        if name == "Name" || name == "Scale" && entity.role().is_some_and(Role::is_character) {
            return false;
        }
    }
    map.fields(id).is_some_and(|o| can_set(o, path))
}

struct Entry<'a> {
    id: Option<u32>,
    fields: &'a dyn Object,
    name: &'a str,
}

fn rows<'a>(map: &'a OpenMap, class: &DataClass) -> Vec<Entry<'a>> {
    if let Some(list) = listed(map, class.kind) {
        return entries(list)
            .filter(|entry| entry.kind().name == class.name)
            .map(|entry| Entry { id: None, fields: entry, name: entry.name() })
            .collect();
    }
    ids(map)
        .filter(|&id| matches_class(map, id, class))
        .filter_map(|id| Some(Entry { id: Some(id), fields: map.fields(id)?, name: "" }))
        .collect()
}

fn matches_class(map: &OpenMap, id: u32, class: &DataClass) -> bool {
    map.entity(id).is_ok_and(|e| e.kind() == class.kind) && map.type_name(id).is_ok_and(|n| n == class.name)
}

pub(super) fn table(project: &Project, args: TableOf) -> Result<DataTable> {
    let map = of_view(project, args.view, args.map)?;
    let all = rows(map, &args.class);
    let view = project.parts.get::<MapViews>()?.get(args.view)?;
    let mut table = DataTable {
        selected: all.iter().filter_map(|entry| entry.id).filter(|&id| view.is_selected(id)).collect(),
        key: String::new(),
        columns: vec![],
        available: vec![],
        rows: vec![],
        total: 0,
        start: 0,
        custom: false,
    };
    let Some(sample) = all.first().map(|entry| entry.fields) else { return Ok(table) };
    table.key = sample.object_type().name.to_string();
    sb_fields::walk(sample, &mut |path, _, _| {
        let path = path.to_string();
        if path != "Name" {
            table.available.push(path)
        }
    });
    let settings = project.shared.get::<Settings>();
    let custom = settings.map_editor.MapDataEditor_EntryView_Columns.get(&table.key);
    table.custom = custom.is_some();
    table.columns = custom.cloned().unwrap_or_else(|| default_columns(sample));
    let paths: Vec<_> = table.columns.iter().map(|p| p.parse::<FieldPath>().ok()).collect();
    let mut issues: HashMap<u32, Vec<Problem>> = HashMap::new();
    if all[0].id.is_some() {
        for issue in overview::issues(project, map)? {
            issues.entry(issue.object).or_default().push(issue);
        }
    }
    let models = if args.class.kind == EntityKind::Models { overview::model_uses(map) } else { HashMap::new() };
    let places = Places::of(project, map);
    let refs = References::of(map);
    let filter = Filter::parse(&args.text, args.exact);
    for (index, Entry { id, fields, name }) in all.into_iter().enumerate() {
        let problems = id.and_then(|id| issues.remove(&id)).unwrap_or_default();
        if args.issues && problems.is_empty() {
            continue;
        }
        let status = id.map(|id| vanilla_status(project, map, id)).unwrap_or_default();
        if args.changed && !matches!(status, VanillaStatus::Modified | VanillaStatus::Added) {
            continue;
        }
        let name = id.map_or_else(|| name.to_owned(), |id| places.shown_name(id));
        let alias = id.and_then(|id| places.alias(project, id)).unwrap_or_default();
        let cells: Vec<_> = paths
            .iter()
            .map(|path| {
                let Some(path) = path else {
                    return DataCell { value: String::new(), editable: false };
                };
                match path.get(fields) {
                    Ok(value) => {
                        let editable = id.is_some_and(|id| editable(map, id, path));
                        let value = if editable { value_text(&value) } else { cell_text(&value) };
                        DataCell { value, editable }
                    }
                    Err(_) => DataCell { value: String::new(), editable: false },
                }
            })
            .collect();
        if !filter.is_empty() {
            let values = cells.iter().map(|cell| cell.value.as_str()).collect::<Vec<_>>().join(" ");
            if !filter.matches(&Candidate::new(&name).alias(&alias).secondary(&values).status(&|| status))
                && !cells.iter().any(|cell| filter.matches(&Candidate::new(&cell.value)))
            {
                continue;
            }
        }
        let used_by = match id {
            Some(id) if args.class.kind == EntityKind::Models => {
                models.get(map.name_of(id).as_ref()).copied().unwrap_or_default()
            }
            Some(id) => refs.to(id).len() as u32,
            None => 0,
        };
        let error = problems.iter().any(|p| p.severity == Severity::Error);
        table.rows.push(DataRow {
            object: id,
            index: index as u32,
            name,
            alias,
            entity_id: sb_maps::read::entity_id(fields).map(|id| id.to_string()),
            issues: problems.into_iter().map(|p| p.message).collect(),
            error,
            used_by,
            status,
            cells,
        });
    }
    let field = table.columns.iter().position(|p| *p == args.sort);
    // Parse numeric columns (including vectors) only once per row.
    let keys = field.map(|field| {
        let mut keys = HashMap::with_capacity(table.rows.len());
        for row in &table.rows {
            keys.insert(row.index, SortKey::new(&row.cells[field].value));
        }
        keys
    });
    let rank = |r: &DataRow| if r.error { 2 } else { u8::from(!r.issues.is_empty()) };
    if !args.sort.is_empty() {
        table.rows.sort_by(|a, b| {
            let order = match args.sort.as_str() {
                "#name" => a.name.cmp(&b.name),
                "#alias" => a.alias.cmp(&b.alias),
                "#issues" => rank(a).cmp(&rank(b)),
                "#used" => a.used_by.cmp(&b.used_by),
                _ => keys.as_ref().map_or(Ordering::Equal, |keys| keys[&a.index].compare(&keys[&b.index])),
            };
            if args.descending {
                order.reverse()
            } else {
                order
            }
        });
    }
    table.total = table.rows.len() as u32;
    let n = args.count.clamp(1, 500);
    let at = args
        .follow
        .and_then(|id| table.rows.iter().position(|r| r.object == Some(id)))
        .map_or(args.start, |i| i as u32);
    table.start = (at.min(table.total.saturating_sub(1)) / n) * n;
    table.rows = table.rows.into_iter().skip(table.start as usize).take(n as usize).collect();
    Ok(table)
}

struct SortKey {
    text: String,
    numbers: Option<Vec<f64>>,
}

impl SortKey {
    fn new(text: &str) -> Self {
        Self { numbers: parse_numbers(text), text: text.to_uppercase() }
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
        let compare = |(a, b): (&f64, &f64)| a.partial_cmp(b).unwrap_or_else(|| b.is_nan().cmp(&a.is_nan()));
        a.iter().zip(b).map(compare).find(|order| order.is_ne()).unwrap_or_else(|| a.len().cmp(&b.len()))
    }
}

#[derive(Debug, Deserialize, TS)]
pub(super) struct SetData {
    view: u32,
    map: DocId,
    /// The objects in this class selected when the field gained focus.
    objects: Vec<u32>,
    path: String,
    text: String,
}

pub(super) fn set(project: &mut Project, args: SetData) -> Result<Option<Changes>> {
    project.take_back()?;
    let map = of_view(project, args.view, args.map)?;
    let Some(&first) = args.objects.first() else { return Err(AppError::invalid("Select a row")) };
    let class = DataClass { kind: map.entity(first)?.kind(), name: map.type_name(first)? };
    let path: FieldPath = args.path.parse()?;
    let step = EditStep { field: args.path.clone(), operator: Operator::Set, value: args.text, value2: String::new() };
    let mut values = Vec::new();
    let mut random = Random::new();
    let mut seen = std::collections::HashSet::new();
    for id in args.objects {
        if !seen.insert(id) {
            continue;
        }
        if !matches_class(map, id, &class) {
            return Err(AppError::invalid("Map Data edits apply to one entry class"));
        }
        if !editable(map, id, &path) {
            return Err(AppError::invalid("This field is read-only"));
        }
        let field = map.fields(id).and_then(|fields| field_at(fields, &args.path, &()));
        let Some(field) = field else { return Err(AppError::invalid("The entry has no editable field at that path")) };
        if FieldKind::of(&field.info.ty) == FieldKind::Unsupported {
            return Err(AppError::invalid("This field has no text representation"));
        }
        let value = step
            .apply(&field.info.ty, &field.value, &mut random)
            .map_err(|reason| AppError::invalid(reason.text(&sb_core::app_host::text(&project.shared))))?;
        values.push(NewValue { object: id, path: path.clone(), value });
    }
    set_fields(project, values)?.map(|step| step.run(project)).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_contract::ProjectType;
    use sb_io::Vector3;
    use sb_maps::read::MapFile;

    #[test]
    fn vectors_sort_by_component_before_text_and_missing_values() {
        let key = SortKey::new;
        assert!(key("1, 2, 0").compare(&key("1, 10, 0")).is_lt());
        assert!(key("2").compare(&key("2, 0")).is_lt());
        assert!(key("2").compare(&key("ABC")).is_lt());
        assert!(key("ABC").compare(&key("")).is_lt());
        assert_eq!(key("Abc").compare(&key("ABC")), Ordering::Equal);
    }

    #[test]
    fn numbers_are_written_like_in_c_sharp() {
        let fixture = include_str!("../../tests/fixtures/map-data/numbers.tsv");
        for line in fixture.lines() {
            let (bits, text) = line.split_once('\t').unwrap();
            let x = f32::from_bits(u32::from_str_radix(bits, 16).unwrap());
            assert_eq!(cell_text(&Value::Vector3(Vector3::new(x, 1.0, 2.5))), text, "{x:?}");
        }
    }

    #[test]
    fn default_columns_match_the_c_sharp_categories() {
        let fixture = include_str!("../../tests/fixtures/map-data/categories.tsv");
        let columns = include_str!("../../tests/fixtures/map-data/columns.tsv");
        let columns: HashMap<_, _> = columns.lines().map(|line| line.split_once('\t').unwrap_or((line, ""))).collect();
        for line in fixture.lines() {
            let [game, category, _, type_name] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("{line}") };
            let game = ProjectType::GAMES.into_iter().find(|kind| format!("{kind:?}") == game).unwrap();
            let map = MapFile::new(game).unwrap();
            let list = match category {
                "Part" => map.parts(),
                "Region" => map.regions(),
                "Event" => map.events(),
                "Model" => map.models(),
                "Route" => map.param("Routes").unwrap(),
                _ => continue,
            };
            let mut types = (0..list.kinds().len()).filter_map(|kind| list.describe_kind(kind));
            let ty = types.find(|ty| *ty.name == *type_name).unwrap_or_else(|| panic!("{game:?} {type_name}"));
            let entry = sb_fields::ObjectValue::new(ty);
            assert_eq!(default_columns(&entry).join(" "), columns[type_name], "{type_name}");
        }
    }
}
