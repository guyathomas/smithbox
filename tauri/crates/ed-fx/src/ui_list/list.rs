//! `fx/effects`, the list of the effects (`FxEffectList.cs`).

use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{AppError, DocId, ListRow, ListSource, Part, Project, Registry, Result, VanillaStatus};
use sb_core::filter::{Candidate, Filter};
use sb_project::vfs::VfsPath;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use ts_rs::TS;

use super::views::{FxViews, Row};
use super::{alias_of, is_unsaved};
use crate::core::{FxBank, FxEntry};
use crate::edits::{text_of, using_resource, FxFavorites, ProjectCheck};

pub(super) fn register(r: &mut Registry) {
    r.list("fx/effects", Arc::new(Effects));
    // Whether the effect of the view is among what a search and a filter leave
    r.query("fx/list/shows", |project, args: Args| {
        let Some(shown) = FxViews::shown(project, args.view)?.map(FxEntry::id) else { return Ok(false) };
        Ok(listed(project, &args)?.iter().any(|entry| entry.versions().contains(&shown)))
    });
    r.query("fx/list/filters", |project, (): ()| {
        let is_older = project.parts.get::<FxBank>()?.format().is_ffx();
        // Their effects have no project check
        Ok(FxListFilter::ALL
            .into_iter()
            .filter(|filter| !(is_older && *filter == FxListFilter::Problems))
            .collect::<Vec<_>>())
    });
}

/// The rows of a list by binders: an effect is under each binder that has it. In the other list the row of an effect has the
/// number of its document.
#[derive(Debug, Default)]
pub(crate) struct RowIds(parking_lot::Mutex<Known>);

impl Part for RowIds {}

#[derive(Debug, Default)]
struct Known {
    ids: HashMap<(String, Option<DocId>), u32>,
    rows: HashMap<u32, (String, Option<DocId>)>,
}

impl RowIds {
    fn id(&self, project: &Project, binder: &VfsPath, main: Option<DocId>) -> u32 {
        let mut known = self.0.lock();
        let key = (binder.key().to_owned(), main);
        if let Some(id) = known.ids.get(&key) {
            return *id;
        }
        let id = project.new_id();
        known.ids.insert(key.clone(), id);
        known.rows.insert(id, key);
        id
    }

    pub fn heading(&self, project: &Project, binder: &VfsPath) -> u32 {
        self.id(project, binder, None)
    }

    pub fn effect(&self, project: &Project, binder: &VfsPath, main: DocId) -> u32 {
        self.id(project, binder, Some(main))
    }

    /// The effect of a row. None for a heading.
    fn doc(&self, bank: &FxBank, row: u32) -> Option<DocId> {
        match self.0.lock().rows.get(&row) {
            Some((_, main)) => *main,
            None => Some(DocId(row)).filter(|doc| bank.has(*doc)),
        }
    }

    /// The key of the binder, if the row is a heading.
    fn binder(&self, row: u32) -> Option<String> {
        self.0.lock().rows.get(&row).filter(|(_, main)| main.is_none()).map(|(binder, _)| binder.clone())
    }
}

/// Which effects are listed, beside the search.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum FxListFilter {
    #[default]
    All,
    Modified,
    Added,
    Unsaved,
    Favorites,
    /// Those that were selected last, the last one first.
    Recent,
    /// Those with the texture or model `resource`. Needs `fx/lookups/scan`; without it only open effects are known.
    UsesResource,
    /// Those in which the last project check found something.
    Problems,
}

impl FxListFilter {
    const ALL: [Self; 8] = [
        Self::All,
        Self::Modified,
        Self::Added,
        Self::Unsaved,
        Self::Favorites,
        Self::Recent,
        Self::UsesResource,
        Self::Problems,
    ];
}

/// `{ view, text, exact, filter, resource, openAll, toggled }`. The last two say which binders are open when the effects are
/// grouped by them: all or none but for `toggled`.
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxListArgs")]
struct Args {
    view: u32,
    #[serde(default)]
    text: String,
    #[serde(default)]
    exact: bool,
    #[serde(default)]
    filter: FxListFilter,
    #[serde(default)]
    resource: String,
    #[serde(default)]
    open_all: bool,
    #[serde(default)]
    toggled: HashSet<u32>,
}

impl Args {
    fn of(args: &Json) -> Result<Self> {
        Self::deserialize(args).map_err(|error| AppError::invalid(error.to_string()))
    }

    fn is_open(&self, heading: u32) -> bool {
        self.open_all != self.toggled.contains(&heading)
    }
}

/// Cells of an effect: the name, the alias if the settings show it, `1` if a save will write it, `1` for a favorite, the number of
/// binders if there are several, the text for the tooltip, and what the menu has to know as JSON (`FxRow`).
/// Those of a heading: the name of the binder, nothing, `1` if a save will write one of the effects, their number, and the path.
struct Effects;

/// The effects with a name in the filter, and those that the list shows in addition to the search.
fn listed<'a>(project: &'a Project, args: &Args) -> Result<Vec<&'a FxEntry>> {
    let bank = project.parts.get::<FxBank>()?;
    let filter = Filter::parse(&args.text, args.exact);
    let matches = |entry: &&FxEntry| {
        if filter.is_empty() {
            return true;
        }
        let (id, alias) = (entry.effect_id().to_string(), alias_of(project, entry.effect_id()));
        let binders: Vec<_> = entry.binders().iter().map(|place| place.binder.name.as_str()).collect();
        let (binders, status) = (binders.join(" "), || entry.vanilla());
        filter.matches(&Candidate::new(&id).alias(&alias).secondary(&binders).split_alias().status(&status))
    };
    let mut found: Vec<_> = bank.effects().filter(matches).collect();
    match args.filter {
        FxListFilter::All => {}
        FxListFilter::Modified => found.retain(|entry| bank.vanilla_of(entry) == VanillaStatus::Modified),
        FxListFilter::Added => found.retain(|entry| bank.vanilla_of(entry) == VanillaStatus::Added),
        FxListFilter::Unsaved => found.retain(|entry| is_any_unsaved(project, bank, entry)),
        FxListFilter::Favorites => {
            let favorites = FxFavorites::known(project);
            found.retain(|entry| favorites.contains(&entry.effect_id()));
        }
        FxListFilter::Recent => {
            let recent = FxFavorites::recent(project);
            let place = |entry: &&FxEntry| recent.iter().position(|id| *id == entry.effect_id());
            found.retain(|entry| place(entry).is_some());
            found.sort_by_key(place);
        }
        FxListFilter::UsesResource => {
            if let Some(users) = using_resource(project, &args.resource)? {
                let users: HashSet<_> = users.into_iter().collect();
                found.retain(|entry| entry.versions().iter().any(|version| users.contains(version)));
            }
        }
        FxListFilter::Problems => {
            let check = project.parts.get::<ProjectCheck>().ok();
            let ids: HashSet<_> =
                check.iter().flat_map(|check| &check.problems).map(|problem| problem.effect).collect();
            found.retain(|entry| ids.contains(&entry.effect_id()));
        }
    }
    Ok(found)
}

fn is_any_unsaved(project: &Project, bank: &FxBank, main: &FxEntry) -> bool {
    bank.versions_of(main).any(|version| is_unsaved(project, version))
}

/// A binder with the effects of it that are listed.
struct Group<'a> {
    name: &'a str,
    path: &'a VfsPath,
    effects: Vec<&'a FxEntry>,
}

/// By the names of the binders, and in them as they are listed.
fn groups<'a>(effects: &[&'a FxEntry]) -> Vec<Group<'a>> {
    let mut groups: BTreeMap<&str, Group> = BTreeMap::new();
    for entry in effects {
        for place in entry.binders() {
            let new = || Group { name: &place.binder.name, path: place.path(), effects: Vec::new() };
            let group = groups.entry(place.path().key()).or_insert_with(new);
            if group.effects.last().is_none_or(|last| last.id() != entry.id()) {
                group.effects.push(entry);
            }
        }
    }
    let mut groups: Vec<_> = groups.into_values().collect();
    groups.sort_by_key(|group| group.name.to_uppercase());
    groups
}

fn is_grouped(project: &Project) -> bool {
    project.shared.get::<Settings>().fx_editor.FxEditor_EffectList_Group_By_Binder
}

fn flag(is_it: bool) -> String {
    if is_it { "1" } else { "" }.to_owned()
}

impl ListSource for Effects {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = Args::of(args)?;
        project.parts.get::<FxViews>()?.get(args.view)?;
        let found = listed(project, &args)?;
        if !is_grouped(project) {
            return Ok(ListContent { rows: found.iter().map(|entry| entry.id().0).collect(), docs: Vec::new() });
        }
        let ids = project.parts.get::<RowIds>()?;
        let mut rows = Vec::new();
        for group in groups(&found) {
            let heading = ids.heading(project, group.path);
            rows.push(heading);
            if args.is_open(heading) {
                rows.extend(group.effects.iter().map(|entry| ids.effect(project, group.path, entry.id())));
            }
        }
        // They would be all effects of the game. The page takes every change of an effect for one of the list
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, args: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let args = Args::of(args)?;
        let (bank, ids) = (project.parts.get::<FxBank>()?, project.parts.get::<RowIds>()?);
        let shown = FxViews::shown(project, args.view)?;
        let picked: HashSet<_> = FxViews::picked(project, args.view)?.into_iter().map(FxEntry::id).collect();
        let favorites = FxFavorites::known(project);
        let with_alias = project.shared.get::<Settings>().fx_editor.FxEditor_EffectList_Display_Aliases;
        // Only for headings, which are few
        let found = match rows.iter().any(|row| ids.binder(*row).is_some()) {
            true => listed(project, &args)?,
            false => Vec::new(),
        };
        let groups: HashMap<_, _> = groups(&found).into_iter().map(|group| (group.path.key(), group)).collect();
        let depth = u8::from(is_grouped(project));

        let effect = |row: u32, entry: &FxEntry| -> Result<ListRow> {
            let info = Row::of(project, shown, &favorites, entry)?;
            let binders: usize = bank.versions_of(entry).map(|version| version.binders().len()).sum();
            let cells = vec![
                info.name.clone(),
                if with_alias { info.alias.clone() } else { String::new() },
                flag(is_any_unsaved(project, bank, entry)),
                flag(info.is_favorite),
                if binders > 1 { binders.to_string() } else { String::new() },
                tooltip(project, bank, entry),
                serde_json::to_string(&info)?,
            ];
            Ok(ListRow {
                vanilla: bank.vanilla_of(entry),
                depth,
                selected: picked.contains(&entry.id()),
                active: shown.is_some_and(|shown| entry.versions().contains(&shown.id())),
                ..ListRow::new(row, cells)
            })
        };
        let row = |row: &u32| {
            if let Some(entry) = ids.doc(bank, *row).filter(|doc| bank.has(*doc)) {
                return effect(*row, bank.entry(entry)?);
            }
            let group = ids.binder(*row).and_then(|key| groups.get(key.as_str()));
            let Some(group) = group else { return Ok(ListRow::gone(*row)) };
            let is_unsaved = group.effects.iter().any(|entry| is_unsaved(project, entry));
            let (name, count) = (group.name.to_owned(), group.effects.len().to_string());
            let cells = vec![name, String::new(), flag(is_unsaved), count, group.path.as_str().to_owned()];
            Ok(ListRow { heading: true, open: Some(args.is_open(*row)), ..ListRow::new(*row, cells) })
        };
        rows.iter().map(row).collect()
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let view = Args::of(args)?.view;
        let (bank, ids) = (project.parts.get::<FxBank>()?, project.parts.get::<RowIds>()?);
        let main = |row: &u32| ids.doc(bank, *row).filter(|doc| bank.has(*doc));
        // An effect can have several rows
        let mut seen = HashSet::new();
        let docs: Vec<_> = selection.ids.iter().filter_map(main).filter(|doc| seen.insert(*doc)).collect();
        let clicked = selection.active.as_ref().and_then(main);
        if docs.is_empty() && !selection.ids.is_empty() {
            return Ok(());
        }
        let of_shown = |entry: &FxEntry| bank.versions_of(entry).next().map(FxEntry::id);
        let shown = FxViews::shown(project, view)?.and_then(of_shown);
        let mut picked: Vec<_> = FxViews::picked(project, view)?.into_iter().map(FxEntry::id).collect();
        match selection.mode {
            SelectMode::Replace => picked = docs,
            SelectMode::Add => {
                picked.extend(docs.iter().filter(|doc| !picked.contains(doc)).copied().collect::<Vec<_>>())
            }
            SelectMode::Toggle => {
                for doc in docs {
                    match picked.iter().position(|other| *other == doc) {
                        Some(index) => _ = picked.remove(index),
                        None => picked.push(doc),
                    }
                }
            }
        }
        // One that was taken away isn't shown. The last one stays, as something else would be a surprise
        let is_picked = |doc: &DocId| picked.contains(doc);
        let shown = clicked.filter(is_picked).or(shown.filter(is_picked)).or(picked.last().copied());
        FxViews::select(project, view, picked, shown)
    }
}

/// Where the effect is and will be, and how it compares with the game's.
fn tooltip(project: &Project, bank: &FxBank, main: &FxEntry) -> String {
    let text = text_of(project);
    let paths = |entry: &FxEntry| entry.binders().iter().map(|place| place.path().to_string()).collect::<Vec<_>>();
    let versions: Vec<_> = bank.versions_of(main).collect();
    let mut lines: Vec<String> = match versions.len() {
        0 | 1 => paths(main),
        _ => (versions.iter().enumerate())
            .map(|(index, version)| {
                text("FX_EffectList_Version_Binders", &[&(index + 1).to_string(), &paths(version).join(", ")])
            })
            .collect(),
    };
    let leaving = main.on_disk().iter().filter(|place| !main.is_in_binder(place.path()));
    lines.extend(leaving.map(|place| text("FX_EffectList_Leaving_Binder", &[place.path().as_str()])));
    if !main.is_new() {
        let is_there = |path: &VfsPath| main.on_disk().iter().any(|place| place.path() == path);
        let joining = main.binders().iter().filter(|place| !is_there(place.path()));
        lines.extend(joining.map(|place| text("FX_EffectList_Joining_Binder", &[&place.binder.name])));
    }
    match bank.vanilla_of(main) {
        VanillaStatus::Modified => lines.push(text("FX_EffectList_Vanilla_Modified", &[])),
        VanillaStatus::Added => lines.push(text("FX_EffectList_Vanilla_Added", &[])),
        _ => {}
    }
    if versions.len() > 1 {
        lines.push(text("FX_EffectList_Copies_Differ", &[&versions.len().to_string()]));
    }
    lines.join("\n")
}
