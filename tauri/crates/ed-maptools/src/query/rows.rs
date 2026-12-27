//! What the lists of both tools have in common, and how a click on a row goes to the object.

use std::collections::HashSet;

use ed_map::session::{navigate, select, HeldMaps, MapSession, MapViews};
use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{ListRow, Project, Result};
use sb_core::filter::{Candidate, Filter};
use sb_maps::query_core::{Category, EditorMaps, EntryKey, QueryMatch, Resolver};
use serde::Deserialize;

/// Which rows of a list to show.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Search {
    /// With the syntax of every search box.
    pub search: String,
    pub exact: bool,
}

impl Search {
    /// The numbers of the rows whose text it finds, out of `count`.
    pub fn rows(&self, count: usize, text: impl Fn(usize) -> String) -> Vec<u32> {
        let filter = (!self.search.is_empty()).then(|| Filter::parse(&self.search, self.exact));
        let is_match = |row: &usize| filter.as_ref().is_none_or(|filter| filter.matches(&Candidate::new(&text(*row))));
        (0..count).filter(is_match).map(|row| row as u32).collect()
    }
}

pub(super) fn content(rows: Vec<u32>) -> ListContent {
    ListContent { rows, docs: Vec::new() }
}

/// A match in a list. With its map in front, unless all are in one.
pub(super) fn labelled(found: &QueryMatch, label: &str, with_map: bool) -> String {
    if with_map {
        format!("{}  {label}", found.map.name)
    } else {
        label.to_owned()
    }
}

/// What is selected in a view, to mark the rows about it. By name, as a map that was read and then loaded has other objects.
pub(super) struct Marked<'a>(HashSet<(&'a str, Category, String)>);

impl<'a> Marked<'a> {
    pub fn new(project: &'a Project, view: u32) -> Result<Self> {
        let entries = super::scope::selected_entries(project, view)?;
        let entry = |(map, object): (&'a ed_map::session::OpenMap, u32)| {
            let category = match map.entity(object).ok()?.kind() {
                ed_map::session::EntityKind::Part => Category::Part,
                ed_map::session::EntityKind::Region => Category::Region,
                _ => Category::Event,
            };
            Some((map.name(), category, map.name_of(object).into_owned()))
        };
        Ok(Self(entries.into_iter().filter_map(entry).collect()))
    }

    fn has(&self, found: &QueryMatch) -> bool {
        !self.0.is_empty() && self.0.contains(&(&*found.map.name, found.entry.category, found.entry.name.clone()))
    }
}

/// A row about a match. The second cell is the name that the map is known by.
pub(super) fn list_row(id: u32, row: Option<(&QueryMatch, String)>, marked: &Marked) -> ListRow {
    let Some((found, text)) = row else { return ListRow::gone(id) };
    ListRow { selected: marked.has(found), ..ListRow::new(id, vec![text, found.map.alias.clone()]) }
}

pub(super) fn clicked(selection: &ListSelection) -> Option<usize> {
    selection.active.or(selection.ids.first().copied()).map(|row| row as usize)
}

/// Selects what was found (`MsbQueryRunner.Jump`). A map that isn't loaded is loaded for it.
pub(super) fn jump(project: &mut Project, view: u32, map: &str, entry: &EntryKey) -> Result<()> {
    let maps = HeldMaps::new(project.parts.get::<MapSession>()?, Some(view));
    let mut object = None;
    maps.with_entries(map, &mut |entries| {
        object = Resolver::of_open(entries).resolve(entry).and_then(|found| found.id);
    });
    match object {
        Some(object) => {
            MapViews::update(project, view, |view| view.show_map(Some(map)))?;
            select(project, view, &[object], SelectMode::Replace)
        }
        None => navigate(project, &["select", map, &entry.name, &format!("{:?}", entry.category)]),
    }
}
