//! The list of maps (`MapListView.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};

use fancy_regex::{Captures, Regex, RegexBuilder};
use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{DocId, ListRow, ListSource, Project, ProjectType, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use sb_maps::read::{maps, MapInfo};
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::{args, flag, Lists, Stored};
use crate::session::{load_maps, LoadProgress, MapLoads, MapSession, MapViews};

pub(super) fn register(r: &mut Registry) {
    r.list("map/list", Arc::new(MapList));
    r.query("map/list/info", info);
    r.query("map/list/chosen", chosen);
    r.edit("map/list/load", |project, args: OfRow| {
        let listing = Listing::new(project, &args.of)?;
        let clicked = row_name(project, args.row)?;
        let maps = listing.selected(project, args.of.view, clicked.as_deref())?;
        load_maps(project, args.of.view, &maps, clicked.as_deref())
    });
}

/// `map/list` with [`OfMaps`]: the open maps, then the pinned ones that aren't open, then the others, each by ID. A
/// search and the filters are for the others alone, so that what is open or pinned can't get out of sight.
///
/// Cells: the ID; the name, if the settings show it; that it is loading or waits for that; whether it isn't saved; why
/// the last save failed; `open`, `pinned` or `closed`; whether it is the last of the first two kinds; and the name in
/// any case.
struct MapList;

/// What the list of maps shows.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OfMaps {
    pub view: u32,
    pub text: String,
    pub exact: bool,
    /// The ID of a filter that the user made.
    pub filter: Option<String>,
    /// Nightreign: the variations of the world that aren't shown, by the tens digit of the last part of the ID.
    pub hidden_variations: Vec<u8>,
    /// Nightreign: only shows tiles of the world.
    pub only_variations: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfMapRow")]
struct OfRow {
    #[serde(flatten)]
    #[ts(flatten)]
    of: OfMaps,
    /// The row that was clicked.
    row: Option<u32>,
}

/// The maps in the order of the list.
struct Listing {
    open: Vec<MapInfo>,
    pinned: Vec<MapInfo>,
    /// Those that the search and the filters let through.
    closed: Vec<MapInfo>,
    /// Without them.
    closed_total: usize,
    is_narrowed: bool,
    bad_patterns: Vec<String>,
}

/// `5255` is `52_55` and `m60525500` is `m60_52_55_00`, so that the underscores can be left out.
fn with_underscores(term: &str) -> Option<String> {
    static DIGITS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?<![0-9_])(m?)((?:[0-9]{2}){2,})(?![0-9_])").expect("the pattern is a good one")
    });
    let grouped = DIGITS.replace_all(term, |found: &Captures<'_, str>| {
        let pairs: Vec<_> = found[2].as_bytes().chunks(2).map(String::from_utf8_lossy).collect();
        format!("{}{}", &found[1], pairs.join("_"))
    });
    (grouped != term).then(|| grouped.into_owned())
}

/// Which variation of the world of Nightreign a tile is of. `None` for a map that is none.
fn variation(map: &str) -> Option<u8> {
    let last: u8 = map.strip_prefix("m60_").filter(|_| map.len() == 12)?.get(6..)?.parse().ok()?;
    (last != 99).then_some(last / 10)
}

/// The patterns of a filter, as far as they are good ones.
struct Patterns {
    needs_all: bool,
    patterns: Vec<Option<Regex>>,
    bad: Vec<String>,
}

impl Patterns {
    fn new(project: &Project, filter: Option<&str>) -> Result<Option<Self>> {
        let Some(set) = filter.and_then(|id| project.parts.get::<Stored>().ok()?.filter(id)) else { return Ok(None) };
        let (needs_all, mut bad) = (set.needs_all(), Vec::new());
        // An empty one doesn't let everything through when one is enough
        let texts = set.patterns().filter(|text| needs_all || !text.is_empty());
        let compiled = texts.map(|text| {
            // One that takes too long gives an error, which is no match
            let regex = RegexBuilder::new(text).case_insensitive(true).backtrack_limit(100_000).build();
            regex.inspect_err(|_| bad.push(text.to_owned())).ok()
        });
        let patterns = compiled.collect();
        Ok(Some(Self { needs_all, patterns, bad }))
    }

    fn matches(&self, map: &str) -> bool {
        let is_match = |regex: &Option<Regex>| regex.as_ref().is_some_and(|regex| regex.is_match(map).unwrap_or(false));
        match self.needs_all {
            true => self.patterns.iter().all(is_match),
            false => self.patterns.iter().any(is_match),
        }
    }
}

impl Listing {
    fn new(project: &Project, of: &OfMaps) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?;
        let (session, stored) = (project.parts.get::<MapSession>()?, project.parts.get::<Stored>()?);
        let settings = &project.shared.get::<Settings>().map_editor;
        let has_variations = model.descriptor.project_type == ProjectType::NR;
        let filter = Filter::parse(&of.text, of.exact).with_alternates(with_underscores);
        let patterns = Patterns::new(project, of.filter.as_deref())?;

        let is_hidden_variation = |map: &str| match variation(map) {
            Some(variation) => of.hidden_variations.contains(&variation),
            None => of.only_variations,
        };
        let is_shown = |map: &MapInfo| {
            let status = || model.files.status(&map.path);
            let candidate = Candidate::new(&map.name).alias(&map.alias).split_text().split_alias().status(&status);
            (settings.MapEditor_Map_List_Display_Chalice_Dungeons || !map.name.contains("m29_"))
                && (settings.MapEditor_Map_List_Display_Asset_Prefabs || !map.name.contains("aep"))
                && !(has_variations && is_hidden_variation(&map.name))
                && patterns.as_ref().is_none_or(|patterns| patterns.matches(&map.name))
                && filter.matches(&candidate)
        };

        let mut all = maps(model);
        all.sort_by(|a, b| a.name.cmp(&b.name));
        let (open, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|map| session.find(&map.name).is_some());
        let (pinned, mut closed): (Vec<_>, Vec<_>) = rest.into_iter().partition(|map| stored.is_pinned(&map.name));
        let closed_total = closed.len();
        closed.retain(is_shown);
        let is_narrowed = !of.text.trim().is_empty()
            || !settings.MapEditor_Map_List_Display_Chalice_Dungeons
            || !settings.MapEditor_Map_List_Display_Asset_Prefabs
            || (has_variations && (of.only_variations || !of.hidden_variations.is_empty()))
            || patterns.is_some();
        let bad_patterns = patterns.map(|patterns| patterns.bad).unwrap_or_default();
        Ok(Self { open, pinned, closed, closed_total, is_narrowed, bad_patterns })
    }

    fn all(&self) -> impl Iterator<Item = &MapInfo> {
        self.open.iter().chain(&self.pinned).chain(&self.closed)
    }

    /// The selected maps that are in the list, in its order, and the one that was clicked.
    fn selected(&self, project: &Project, view: u32, clicked: Option<&str>) -> Result<Vec<String>> {
        let selected = &project.parts.get::<MapViews>()?.get(view)?.page.maps;
        let is_selected = |map: &&MapInfo| selected.contains(&map.name);
        let mut maps: Vec<_> = self.all().filter(is_selected).map(|map| map.name.clone()).collect();
        if let Some(clicked) = clicked.filter(|clicked| !maps.iter().any(|map| map == clicked)) {
            maps.insert(0, clicked.to_owned());
        }
        Ok(maps)
    }
}

fn row_name(project: &Project, row: Option<u32>) -> Result<Option<String>> {
    let lists = project.parts.get::<Lists>()?;
    Ok(row.and_then(|row| lists.maps.of(row)))
}

impl ListSource for MapList {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let listing = Listing::new(project, &args(of)?)?;
        let ids = &project.parts.get::<Lists>()?.maps;
        let rows = listing.all().map(|map| ids.id(project, &map.name)).collect();
        // The mark for what isn't saved
        let docs = project.parts.get::<MapSession>()?.maps().iter().flat_map(|map| map.docs()).collect();
        Ok(ListContent { rows, docs })
    }

    fn rows(&self, project: &Project, of: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let view = args::<OfMaps>(of)?.view;
        let model = project.parts.get::<ProjectModel>()?;
        let (session, stored) = (project.parts.get::<MapSession>()?, project.parts.get::<Stored>()?);
        let (words, settings) = (project.shared.get::<Localization>(), project.shared.get::<Settings>());
        let settings = &settings.map_editor;
        let shown = project.parts.get::<MapViews>()?.get(view)?;
        let lists = project.parts.get::<Lists>()?;
        let known: HashMap<_, _> = maps(model).into_iter().map(|map| (map.name.clone(), map)).collect();
        let pending = project.parts.get::<MapLoads>()?.pending(&project.shared).into_iter();
        let pending: HashMap<_, _> = pending.map(|(map, _, is_queued)| (map, is_queued)).collect();
        let is_pinned = |map: &&String| session.find(map).is_none() && stored.is_pinned(map);
        let last_open = known.keys().filter(|map| session.find(map).is_some()).max();
        let last_pinned = known.keys().filter(is_pinned).max();

        let row = |id: &u32| {
            let Some(map) = lists.maps.of(*id).and_then(|name| known.get(&name)) else { return ListRow::gone(*id) };
            let open = session.find(&map.name);
            let marker = pending.get(map.name.as_str()).map(|is_queued| match is_queued {
                true => words.get("MAP_List_Queued_Marker"),
                false => words.get("MAP_List_Loading_Marker"),
            });
            let is_unsaved = open.is_some_and(|open| open.docs().any(|doc| project.documents().is_unsaved(doc)));
            let save_error = open.and_then(|open| session.save_error(open.id()));
            let kind = match open {
                Some(_) => "open",
                None if stored.is_pinned(&map.name) => "pinned",
                None => "closed",
            };
            let is_last = [last_open, last_pinned].contains(&Some(&map.name));
            let shows_name = settings.MapEditor_Map_List_Display_Map_Aliases;
            let cells = vec![
                map.name.clone(),
                if shows_name { map.alias.clone() } else { String::new() },
                marker.unwrap_or_default().to_owned(),
                flag(is_unsaved),
                save_error.map(|error| error.message.clone()).unwrap_or_default(),
                kind.to_owned(),
                flag(is_last),
                map.alias.clone(),
            ];
            let mut row = ListRow::new(*id, cells);
            if open.is_none() && settings.MapEditor_Vanilla_Highlight {
                row.vanilla = model.files.status(&map.path);
            }
            row.selected = shown.page.maps.contains(&map.name);
            row.active = shown.map() == Some(&map.name);
            row
        };
        Ok(ids.iter().map(row).collect())
    }

    /// An open map that is clicked becomes the one that the view shows.
    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let view = args::<OfMaps>(of)?.view;
        let lists = project.parts.get::<Lists>()?;
        let names: Vec<_> = selection.ids.iter().filter_map(|id| lists.maps.of(*id)).collect();
        let clicked = selection.active.and_then(|id| lists.maps.of(id));
        let session = project.parts.get::<MapSession>()?;
        let clicked = clicked.filter(|map| session.find(map).is_some());
        MapViews::update(project, view, |view| {
            let maps = &mut view.page.maps;
            match selection.mode {
                SelectMode::Replace => *maps = names,
                SelectMode::Add => {
                    for name in names {
                        if !maps.contains(&name) {
                            maps.push(name);
                        }
                    }
                }
                SelectMode::Toggle => {
                    for name in names {
                        match maps.iter().position(|map| *map == name) {
                            Some(at) => drop(maps.remove(at)),
                            None => maps.push(name),
                        }
                    }
                }
            }
            let clicked = clicked.filter(|map| view.page.maps.contains(map));
            view.note_selection();
            if clicked.is_some() {
                view.show_map(clicked.as_deref());
            }
        })
    }
}

/// Maps of one game that the user can leave out of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum SpecialMaps {
    ChaliceDungeons,
    AssetPrefabs,
    Variations,
}

impl SpecialMaps {
    fn of(game: ProjectType) -> Option<Self> {
        Some(match game {
            ProjectType::BB => Self::ChaliceDungeons,
            ProjectType::DB | ProjectType::DB_NT => Self::AssetPrefabs,
            ProjectType::NR => Self::Variations,
            _ => return None,
        })
    }
}

/// What is above and below the list of maps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MapListInfo {
    /// How many of the closed maps that aren't pinned are listed.
    pub shown: usize,
    pub total: usize,
    /// Whether a search or a filter can leave some of them out.
    pub is_narrowed: bool,
    /// Those of the filter that are no regular expressions.
    pub bad_patterns: Vec<String>,
    pub special: Option<SpecialMaps>,
    /// Of the maps that this view loads.
    pub progress: LoadProgress,
    /// Another number once more is known of how the files compare with the game's.
    pub status_version: u32,
}

fn info(project: &Project, of: OfMaps) -> Result<MapListInfo> {
    let Listing { closed, closed_total, is_narrowed, bad_patterns, .. } = Listing::new(project, &of)?;
    Ok(MapListInfo {
        shown: closed.len(),
        total: closed_total,
        is_narrowed,
        bad_patterns,
        special: SpecialMaps::of(project.parts.get::<ProjectModel>()?.descriptor.project_type),
        progress: project.parts.get::<MapLoads>()?.progress(&project.shared, of.view),
        status_version: project.parts.get::<ProjectModel>()?.files.status_version(),
    })
}

/// The maps that the menu of a row is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChosenMaps {
    /// In the order of the list.
    pub maps: Vec<ChosenMap>,
    /// Whether any view is loading a map.
    pub is_loading: bool,
    /// How many steps would leave the histories with the open ones.
    pub dropped_steps: usize,
    /// How many maps are pinned in all.
    pub pins: usize,
    /// Elden Ring: those that have others at the same place.
    pub related: Vec<String>,
    /// The tiles beside them that can be loaded, clockwise from the north. Null when none is a tile of the world.
    pub adjacent: Option<Vec<Vec<String>>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChosenMap {
    pub name: String,
    pub alias: String,
    /// Null when it isn't open.
    pub doc: Option<DocId>,
    pub is_loading: bool,
    pub is_pinned: bool,
}

fn chosen(project: &Project, args: OfRow) -> Result<ChosenMaps> {
    let clicked = row_name(project, args.row)?;
    let names = Listing::new(project, &args.of)?.selected(project, args.of.view, clicked.as_deref())?;
    let model = project.parts.get::<ProjectModel>()?;
    let (session, stored) = (project.parts.get::<MapSession>()?, project.parts.get::<Stored>()?);
    let loads = project.parts.get::<MapLoads>()?;
    let pending = loads.pending(&project.shared);
    let known = maps(model);
    let map = |name: &String| ChosenMap {
        alias: known.iter().find(|map| map.name == *name).map(|map| map.alias.clone()).unwrap_or_default(),
        doc: session.find(name).map(|map| map.id()),
        is_loading: pending.iter().any(|(map, _, is_queued)| map == name && !is_queued),
        is_pinned: stored.is_pinned(name),
        name: name.clone(),
    };
    let steps = |name: &String| Some(project.count_touching(session.find(name)?.id()));
    let game = model.descriptor.project_type;
    let is_world = |name: &&String| name.starts_with("m60") || name.starts_with("m61");
    let related = names.iter().filter(|name| game == ProjectType::ER && is_world(name)).cloned().collect();
    let has_tiles = matches!(game, ProjectType::ER | ProjectType::NR);
    let tiles: Vec<_> = names.iter().filter_map(|name| tile(name)).filter(|_| has_tiles).collect();
    let can_load: HashSet<&str> = known.iter().map(|map| map.name.as_str()).collect();
    let can_load = |name: &str| {
        can_load.contains(name) && session.find(name).is_none() && !pending.iter().any(|(map, ..)| *map == name)
    };
    Ok(ChosenMaps {
        maps: names.iter().map(map).collect(),
        is_loading: loads.is_busy(),
        dropped_steps: names.iter().filter_map(steps).sum(),
        pins: stored.pins(),
        related,
        adjacent: (!tiles.is_empty()).then(|| adjacent(&tiles, can_load)),
    })
}

/// The parts of the ID of a tile of the world (`MapTileOutlineTool.GetTileScale`). `None` for any other map, and for one
/// that is only a sky.
fn tile(map: &str) -> Option<[u8; 4]> {
    let parts: Vec<u8> = map.trim_start_matches('m').split('_').map(|part| part.parse().ok()).collect::<Option<_>>()?;
    let parts: [u8; 4] = parts.try_into().ok()?;
    let [area, x, z, last] = parts;
    (matches!(area, 60 | 61) && x != 0 && z != 0 && last != 99 && last % 10 <= 2).then_some(parts)
}

/// The tiles of the same size that are beside these, by direction. East is a higher number for X, north one for Z.
fn adjacent(tiles: &[[u8; 4]], can_load: impl Fn(&str) -> bool) -> Vec<Vec<String>> {
    const DIRECTIONS: [(i32, i32); 8] = [(0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1)];
    let beside = |(right, up): (i32, i32)| {
        let mut found: Vec<String> = Vec::new();
        for [area, x, z, last] in tiles {
            let (x, z) = (i32::from(*x) + right, i32::from(*z) + up);
            let name = format!("m{area:02}_{x:02}_{z:02}_{last:02}");
            let is_tile = (1..=99).contains(&x) && (1..=99).contains(&z);
            if is_tile && can_load(&name) && !found.contains(&name) {
                found.push(name);
            }
        }
        found
    };
    DIRECTIONS.into_iter().map(beside).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn underscores_can_be_left_out() {
        let grouped = |term| with_underscores(term);
        assert_eq!(grouped("5255").as_deref(), Some("52_55"));
        assert_eq!(grouped("m60525500").as_deref(), Some("m60_52_55_00"));
        assert_eq!(grouped("525"), None);
        assert_eq!(grouped("52"), None);
        assert_eq!(grouped("52_5500"), None);
        assert_eq!(grouped("limgrave"), None);
    }

    #[test]
    fn tiles_have_variations_and_neighbours() {
        assert_eq!(
            ["m60_44_50_20", "m60_44_50_02", "m60_44_50_99", "m10_00_00_00", "m60"].map(variation),
            [Some(2), Some(0), None, None, None]
        );
        assert_eq!(["m60_44_50_03", "m60_00_50_00", "m10_01_01_00", "m60_44_50_99"].map(tile), [None; 4]);
        let tiles = ["m60_01_99_10", "m60_02_99_10"].map(|map| tile(map).unwrap());
        let found = adjacent(&tiles, |map| map != "m60_02_98_10");
        assert_eq!(found[0], Vec::<String>::new());
        assert_eq!(found[2], ["m60_02_99_10", "m60_03_99_10"]);
        assert_eq!(found[4], ["m60_01_98_10"]);
        assert_eq!(found[6], ["m60_01_99_10"]);
    }
}
