//! Used By: which parts of the maps have a model (`ModelInstanceFinder.cs`). The maps are read once, and only the names are kept.

use std::sync::Arc;
use std::thread;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{
    AppError, ErrorCode, ListRow, ListSource, Part, Project, ProjectType, Registry, Result, TaskContext,
};
use sb_maps::read::{entries, maps, MapFile, MapInfo, MapReader};
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::shown;
use crate::model_core::{text_of, ModelBank};
use crate::model_edits::OfView;

pub(super) fn register(r: &mut Registry) {
    r.query("model/used-by/name", |project, args: OfView| {
        let Some(doc) = shown(project, args.view)? else { return Ok(None) };
        let map = project.parts.get::<ModelBank>()?.container(doc.container)?.map.clone();
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        Ok(Some(msb_name(game, &doc.name, map.as_deref())))
    });
    r.task("model/used-by/read", |cx, args: Files| read(&cx, args));
    r.query("model/used-by/index", |project, args: Files| Ok(index(project, args.vanilla).map(Index::counts)));
    r.query("model/used-by/found", |project, args: Find| {
        Ok(index(project, args.vanilla).map(|index| index.find(&args.model, args.loose).counts()))
    });
    r.list("model/used-by", Arc::new(Parts));
}

/// The name that the parts of a map have for a model. It is that of the file, but map pieces lose the map.
pub fn msb_name(game: ProjectType, name: &str, map: Option<&str>) -> String {
    let after_m = name.strip_prefix(['m', 'M']);
    let (Some(map), Some(after_m)) = (map, after_m) else { return name.to_owned() };
    let is_digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    match game {
        // The area comes last: m1000B0A10 is m1000B0
        ProjectType::DS1 | ProjectType::DS1R => {
            let area = name.len().checked_sub(3).filter(|at| *at > 1 && name.is_char_boundary(*at));
            let split = area.map(|at| name.split_at(at));
            let split = split.filter(|(_, area)| area.starts_with(['a', 'A']) && is_digits(&area[1..]));
            split.map_or(name, |(name, _)| name).to_owned()
        }
        ProjectType::DES | ProjectType::DS2 | ProjectType::DS2S => name.to_owned(),
        // m10_00_00_00_001000 is m001000
        _ => {
            let is_map =
                |start: &str| start.eq_ignore_ascii_case(map) && name.as_bytes().get(start.len()) == Some(&b'_');
            if let Some(start) = name.get(..map.len()).filter(|start| is_map(start)) {
                return format!("m{}", &name[start.len() + 1..]);
            }
            let parts: Vec<_> = after_m.split('_').collect();
            match parts[..] {
                [a, b, c, d, number]
                    if [a, b, c, d].iter().all(|part| part.len() == 2 && is_digits(part))
                        && number.len() == 6
                        && is_digits(number) =>
                {
                    format!("m{number}")
                }
                _ => name.to_owned(),
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "UsedByFiles")]
pub struct Files {
    /// Whether the maps are those of the game, without the changes of the project.
    pub vanilla: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct MapPart {
    name: String,
    /// Such as `Enemy`.
    kind: &'static str,
    /// In lower case.
    model: String,
}

struct Map {
    name: String,
    alias: String,
    parts: Vec<MapPart>,
}

/// What was read of one set of files.
struct Index {
    id: u32,
    maps: Vec<Map>,
}

#[derive(Default)]
struct Indices {
    of_project: Option<Index>,
    of_game: Option<Index>,
}

impl Part for Indices {}

fn index(project: &Project, vanilla: bool) -> Option<&Index> {
    let indices = project.parts.get::<Indices>().ok()?;
    if vanilla { &indices.of_game } else { &indices.of_project }.as_ref()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "UsedByCounts")]
pub struct Counts {
    /// For the list `model/used-by`. It changes when the maps are read again.
    pub id: u32,
    pub parts: usize,
    pub maps: usize,
    pub models: usize,
}

/// The parts that have one of the models.
pub struct Found<'a> {
    index: &'a Index,
    /// The places of maps, with those of their parts.
    maps: Vec<(usize, Vec<usize>)>,
}

impl Index {
    fn counts(&self) -> Counts {
        let parts = self.maps.iter().flat_map(|map| &map.parts);
        let models: std::collections::HashSet<_> = parts.clone().map(|part| &part.model).collect();
        Counts { id: self.id, parts: parts.count(), maps: self.maps.len(), models: models.len() }
    }

    /// `loose` finds every model with the text in its name.
    fn find(&self, model: &str, loose: bool) -> Found<'_> {
        let model = model.trim().to_lowercase();
        let is_it = |part: &MapPart| if loose { part.model.contains(&model) } else { part.model == model };
        let of_map = |map: &Map| -> Vec<usize> {
            let parts = map.parts.iter().enumerate();
            parts.filter(|(_, part)| !model.is_empty() && is_it(part)).map(|(index, _)| index).collect()
        };
        let maps = self.maps.iter().map(of_map).enumerate().filter(|(_, parts)| !parts.is_empty());
        Found { index: self, maps: maps.collect() }
    }
}

impl Found<'_> {
    fn counts(&self) -> Counts {
        let parts =
            self.maps.iter().flat_map(|(map, parts)| parts.iter().map(|part| &self.index.maps[*map].parts[*part]));
        let models: std::collections::HashSet<_> = parts.clone().map(|part| &part.model).collect();
        Counts { id: self.index.id, parts: parts.count(), maps: self.maps.len(), models: models.len() }
    }
}

/// Reads all maps. One that can't be read is left out, with a line in the log.
fn read(cx: &TaskContext, args: Files) -> Result<Counts> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("MODEL_InstanceFinder_Header"));
    let (id, reader, all) = cx.edit(|project| {
        let model = project.parts.get::<ProjectModel>()?;
        let text = text_of(project.shared.get::<Localization>());
        let reader = MapReader::new(model, &project.shared.get::<Settings>(), &text);
        let maps = maps(model);
        Ok((project.new_id(), reader, maps))
    })?;
    let threads = thread::available_parallelism().map_or(1, usize::from).min(8);
    let mut read = Vec::with_capacity(all.len());
    for batch in all.chunks(threads) {
        let done = read.len();
        cx.progress(done, all.len())?;
        cx.message(words.format("MODEL_InstanceFinder_Reading_Maps", &[&done, &all.len()]));
        let of = |map: &MapInfo| {
            let file = if args.vanilla { reader.read_vanilla(map) } else { reader.read(map) };
            file.map(|file| parts_of(&file))
        };
        read.extend(thread::scope(|scope| {
            let running: Vec<_> = batch.iter().map(|map| scope.spawn(|| of(map))).collect();
            let panicked = || Err(AppError::internal("Something went wrong inside Smithbox"));
            running.into_iter().map(|thread| thread.join().unwrap_or_else(|_| panicked())).collect::<Vec<_>>()
        }));
    }
    let mut maps = Vec::with_capacity(all.len());
    for (map, parts) in all.into_iter().zip(read) {
        match parts {
            Ok(parts) => maps.push(Map { name: map.name, alias: map.alias, parts }),
            // Not every map of a project is one that the game has
            Err(error) if args.vanilla && error.code == ErrorCode::NotFound => {}
            Err(error) => {
                tracing::error!(
                    "{} {error}",
                    words.format("MODEL_InstanceFinder_Log_Failed_MSB_Read", &[&map.path.as_str()])
                );
            }
        }
    }
    maps.sort_by(|a, b| a.name.cmp(&b.name));
    let index = Index { id, maps };
    let counts = index.counts();
    cx.edit(|project| {
        let indices = project.parts.get_or_default::<Indices>();
        let place = if args.vanilla { &mut indices.of_game } else { &mut indices.of_project };
        if place.as_ref().is_none_or(|before| before.id < index.id) {
            *place = Some(index);
        }
        Ok(())
    })?;
    Ok(counts)
}

/// In the order of their names.
fn parts_of(file: &MapFile) -> Vec<MapPart> {
    let part = |part: &dyn sb_msb::MsbEntry| {
        let model = sb_fields::get(part, "ModelName").ok()?;
        let model = model.as_str().filter(|model| !model.is_empty())?.to_lowercase();
        Some(MapPart { name: part.name().to_owned(), kind: part.kind().name, model })
    };
    let mut parts: Vec<_> = entries(file.parts()).filter_map(part).collect();
    parts.sort_by(|a, b| a.name.cmp(&b.name));
    parts
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FindUsedBy")]
pub struct Find {
    pub vanilla: bool,
    pub model: String,
    /// Whether to find every model with the text in its name.
    pub loose: bool,
}

/// `model/used-by` with `{ id, vanilla, model, loose, open }`: the maps with the parts of those that are in `open`, which has the ids
/// of their rows. Cells of a map: its name, alias, how many parts, and the link to it. Cells of a part: its name, type, and link.
struct Parts;

#[derive(Deserialize)]
struct OfParts {
    id: u32,
    #[serde(flatten)]
    find: Find,
    #[serde(default)]
    open: Vec<u32>,
}

impl OfParts {
    fn read(of: &Json) -> Result<Self> {
        Self::deserialize(of).map_err(|error| AppError::invalid(error.to_string()))
    }

    fn index<'a>(&self, project: &'a Project) -> Option<&'a Index> {
        index(project, self.find.vanilla).filter(|index| index.id == self.id)
    }
}

/// The maps come first, and then the parts of the first one.
fn first_parts(index: &Index) -> Vec<u32> {
    let mut next = index.maps.len();
    let mut first = |map: &Map| {
        next += map.parts.len();
        (next - map.parts.len()) as u32
    };
    index.maps.iter().map(&mut first).collect()
}

impl ListSource for Parts {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let of = OfParts::read(of)?;
        let Some(index) = of.index(project) else { return Ok(ListContent::default()) };
        let first = first_parts(index);
        let mut rows = Vec::new();
        for (map, parts) in index.find(&of.find.model, of.find.loose).maps {
            rows.push(map as u32);
            if of.open.contains(&(map as u32)) {
                rows.extend(parts.into_iter().map(|part| first[map] + part as u32));
            }
        }
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, of: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let of = OfParts::read(of)?;
        let Some(index) = of.index(project) else { return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect()) };
        let (first, found) = (first_parts(index), index.find(&of.find.model, of.find.loose));
        let row = |id: &u32| {
            if let Some(map) = index.maps.get(*id as usize) {
                let of_map = found.maps.binary_search_by_key(&(*id as usize), |(map, _)| *map);
                let count = of_map.map_or(0, |at| found.maps[at].1.len());
                let link = format!("map/load/{}", map.name);
                let cells = vec![map.name.clone(), map.alias.clone(), count.to_string(), link];
                return ListRow { open: Some(of.open.contains(id)), ..ListRow::new(*id, cells) };
            }
            let place = first.partition_point(|first| first <= id).checked_sub(1);
            let part =
                place.and_then(|map| Some((&index.maps[map], index.maps[map].parts.get((id - first[map]) as usize)?)));
            let Some((map, part)) = part else { return ListRow::gone(*id) };
            let link = format!("map/select/{}/{}/Part", map.name, part.name);
            ListRow { depth: 1, ..ListRow::new(*id, vec![part.name.clone(), part.kind.to_owned(), link]) }
        };
        Ok(ids.iter().map(row).collect())
    }

    /// A click follows the link of the row.
    fn select(&self, _project: &mut Project, _of: &Json, _selection: ListSelection) -> Result<()> {
        Ok(())
    }
}
