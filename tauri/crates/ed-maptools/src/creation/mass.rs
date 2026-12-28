//! One part per matching model, laid out across adjacent grids.
use super::*;
use ed_preview::browser::{models, Browse};
use sb_core::filter::{Candidate, Filter};
use sb_project::project_model::ProjectModel;
use sb_render::preview::ModelPreviewKind;
use sb_settings::Localization;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Deserialize, TS)]
enum Source {
    Characters,
    Assets,
}

#[derive(Deserialize, TS)]
pub(super) struct Query {
    target: CreationTarget,
    source: Source,
    category: Option<String>,
    filter: String,
    exact: bool,
}

#[derive(Serialize, TS)]
pub(super) struct Catalog {
    class: Option<String>,
    categories: Vec<(String, usize)>,
    matches: Vec<GridModel>,
}

#[derive(Serialize, TS)]
struct GridModel {
    id: String,
    model: String,
    alias: String,
}

#[derive(Deserialize, TS)]
struct Grid {
    columns: u32,
    rows: u32,
    x: f32,
    z: f32,
    gap: f32,
}

impl Grid {
    fn offset(&self, index: usize) -> Result<Vector3> {
        let total = u64::from(self.columns) * u64::from(self.rows);
        if total == 0 {
            return Err(AppError::invalid("At least one column and row are required"));
        }
        let index = index as u64;
        let grid = index / total;
        let row = (index % total) / u64::from(self.columns);
        let column = index % u64::from(self.columns);
        let width = (self.columns - 1) as f32 * self.x + self.gap;
        check_position(Vector3::new(grid as f32 * width + column as f32 * self.x, 0., row as f32 * self.z))
    }
}

fn category(id: &str) -> String {
    let bytes = id.as_bytes();
    if bytes.len() >= 7
        && bytes[..3].eq_ignore_ascii_case(b"aeg")
        && bytes[3..6].iter().all(u8::is_ascii_digit)
        && bytes[6] == b'_'
    {
        return id[..6].to_ascii_uppercase();
    }
    id.chars().take(3).collect()
}

fn model_name(name: String) -> String {
    if name.get(..3).is_some_and(|start| start.eq_ignore_ascii_case("aeg")) {
        name.to_ascii_uppercase()
    } else {
        name
    }
}

pub(super) fn catalog(p: &Project, query: Query) -> Result<Catalog> {
    let map = query.target.check(p)?;
    let (kind, classes): (_, &[&str]) = match query.source {
        Source::Characters => (ModelPreviewKind::Character, &["Enemy"]),
        Source::Assets => (ModelPreviewKind::Asset, &["Asset", "Object"]),
    };
    let choices = actions::classes(map, EntityKind::Part);
    let class = classes.iter().find(|name| choices.contains(name)).map(|name| name.to_string());
    let filter = Filter::parse(&query.filter, query.exact);
    let project = p.parts.get::<ProjectModel>()?;
    let all = models(project, &Browse { kind, map: None, filter: String::new(), exact: false });
    let mut categories = BTreeMap::new();
    let mut matches = Vec::new();
    for item in all {
        if matches!(query.source, Source::Assets) {
            if item.id.to_ascii_lowercase().ends_with("_l") {
                continue;
            }
            let group = category(&item.id);
            let (_, count) = categories.entry(to_lower_invariant(&group)).or_insert_with(|| (group.clone(), 0usize));
            *count += 1;
            if !query.category.as_ref().is_some_and(|name| name.eq_ignore_ascii_case(&group)) {
                continue;
            }
        }
        let candidate = Candidate::new(&item.model_name).alias(&item.alias).secondary(&item.id);
        if filter.matches(&candidate) {
            matches.push(GridModel { id: item.id, model: model_name(item.model_name), alias: item.alias });
        }
    }
    Ok(Catalog { class, categories: categories.into_values().collect(), matches })
}

#[derive(Deserialize, TS)]
pub(super) struct GridRequest {
    query: Query,
    grid: Grid,
    // The ordered file and MSB model names shown before Apply.
    expected: Vec<(String, String)>,
}

pub(super) fn create(cx: TaskContext, request: GridRequest) -> Result<Vec<u32>> {
    let GridRequest { query, grid, expected } = request;
    let target = query.target;
    let (entry, mut used, mut numbers, origin, inverse, items) = cx.read(|p| {
        let map = target.check(p)?;
        let catalog = catalog(p, query)?;
        let class = catalog.class.ok_or_else(|| AppError::invalid("The map cannot store this type of part"))?;
        let shown = catalog.matches.iter().map(|c| (&c.id, &c.model));
        if catalog.matches.is_empty() || shown.ne(expected.iter().map(|(id, model)| (id, model))) {
            return Err(stale());
        }
        cx.title(p.shared.get::<Localization>().get("MAP_MassCreate_Progress_Name"));
        Ok((
            blank(map, EntityKind::Part, &class)?,
            names(map),
            PartNumbers::of(map, &HashSet::new()),
            target.origin(p)?,
            target.inverse(p, map)?,
            catalog.matches,
        ))
    })?;
    let count = items.len();
    let mut objects = Vec::with_capacity(count);
    for (i, choice) in items.into_iter().enumerate() {
        if i % 32 == 0 {
            cx.progress(i, count)?;
        }
        let local = check_position((origin + grid.offset(i)?).transform(&inverse))?;
        let mut copy = entry.copy_entry();
        let part = writable(&mut copy)?;
        sb_fields::set(part, "ModelName", choice.model.clone().into())?;
        part_name(part, &choice.model, &mut numbers, &mut used)?;
        sb_fields::set(part, "Position", local.into())?;
        objects.push(object(EntityKind::Part, copy));
    }
    cx.progress(count, count)?;
    cx.edit(|p| {
        cx.check()?;
        insert(p, target, objects, format!("Create {count} parts"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn offsets_and_asset_categories_match_csharp() {
        let data: Value = serde_json::from_str(include_str!("../../tests/fixtures/create/placement.json")).unwrap();
        for item in data["positions"].as_array().unwrap() {
            let grid: Grid = serde_json::from_value(item.clone()).unwrap();
            let v = grid.offset(item["i"].as_u64().unwrap() as usize).unwrap();
            let point: [f32; 3] = serde_json::from_value(item["point"].clone()).unwrap();
            assert_eq!([v.x, v.y, v.z], point);
        }
        for item in data["categories"].as_array().unwrap() {
            assert_eq!(category(item["id"].as_str().unwrap()), item["category"]);
        }
        assert_eq!(model_name("aeg002_102".into()), "AEG002_102");
    }

    #[test]
    fn invalid_offsets_never_publish_a_partial_grid() {
        let mut grid = Grid { columns: 0, rows: 1, x: 1., z: 1., gap: 0. };
        assert!(grid.offset(0).is_err());
        grid.columns = 4;
        grid.x = f32::MAX;
        assert!(grid.offset(3).is_err());
        grid.columns = u32::MAX;
        grid.rows = u32::MAX;
        grid.x = 1.;
        assert_eq!(grid.offset(12).unwrap(), Vector3::new(12., 0., 0.));
    }
}
