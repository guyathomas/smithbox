//! The lists of the Map Editor's page: the maps, and what is in the one that a view shows. Packages `map-shell-ui`,
//! `map-list-ui` and `map-content-ui` (tauri/docs/packages/map-page.md), and `map-data-ui` (map-data-ui.md beside it).
//!
//! - [`maps`]: the list of maps, what is selected in it, and the tiles beside one.
//! - [`stored`]: the pinned maps and the filters for the list, which are files of the project.
//! - [`contents`]: the tree of a map, with what is open and hidden in it.
//! - [`data`]: the entries of a map as a table, by category.
//! - [`asks`]: smaller questions, such as what is selected and which maps an edit changed.

mod asks;
mod contents;
mod data;
mod maps;
mod stored;

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::event::ViewChange;
use sb_contract::{AppError, Part, Project, Registry, Result};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value as Json;

pub use asks::*;
pub use contents::*;
pub use data::*;
pub use maps::*;
pub use stored::*;

use crate::session::{emit, EntityKind, MapViews};

/// What the lists of a view keep.
#[derive(Debug, Clone, Default)]
pub struct Page {
    /// The maps that are selected in the list. The one that the view shows is another matter: that is an open one.
    maps: Vec<String>,
    /// Rows of the contents that the user opened or closed. The others are as the settings say.
    folds: HashMap<u32, bool>,
    /// The same for what a search found, which is open until the user closes it. Forgotten with another search.
    found_folds: (Search, HashMap<u32, bool>),
    /// What is searched for among the properties.
    pub(crate) properties: Search,
}

/// What the lists need besides the maps. It is there as long as the Map Editor is.
#[derive(Debug, Default)]
pub(crate) struct Lists {
    maps: RowIds<String>,
    /// The categories of the contents, and the types in them.
    groups: RowIds<(EntityKind, Option<String>)>,
    /// What the last search of a view found.
    found: Mutex<HashMap<u32, Found>>,
    /// Objects that the viewports don't show.
    hidden: HashSet<u32>,
    /// Entries that are no objects: the map, the list, and the place in it.
    listed: RowIds<(u32, &'static str, usize)>,
    /// What the check before a save says about the maps whose data is shown.
    checked: Mutex<HashMap<u32, data::Checked>>,
}

impl Part for Lists {}

impl Page {
    /// The view shows another map. The selection in the list goes with it, unless it has the map already.
    pub(crate) fn follow(&mut self, map: Option<&str>) -> bool {
        let new = map.filter(|map| !self.maps.iter().any(|other| other == map));
        if let Some(map) = new {
            self.maps = vec![map.to_owned()];
        }
        new.is_some()
    }
}

#[derive(Debug, Clone)]
struct Found {
    map: u32,
    changes: u64,
    search: Search,
    objects: Arc<HashSet<u32>>,
}

pub fn register(r: &mut Registry) {
    maps::register(r);
    stored::register(r);
    contents::register(r);
    asks::register(r);
    data::register(r);
}

/// The search of a list, which is among its arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub(crate) struct Search {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub exact: bool,
}

fn args<T: DeserializeOwned>(args: &Json) -> Result<T> {
    T::deserialize(args).map_err(|error| AppError::invalid(format!("Wrong arguments of a list: {error}")))
}

fn flag(is_it: bool) -> String {
    if is_it { "1" } else { "" }.to_owned()
}

/// Tells every view that its lists are other ones now.
/// Tells that the page of a view looks different, for the tools of other crates.
pub fn tell(project: &Project, view: u32) {
    emit(project, view, ViewChange::Filter);
}

/// Every view of the maps shows something else.
pub fn tell_all(project: &Project) {
    emit_to_all(project);
}

pub(crate) fn emit_to_all(project: &Project) {
    let views = project.parts.get::<MapViews>().map(|views| views.open_views().map(|(view, _)| view).collect());
    for view in views.unwrap_or_else(|_| Vec::new()) {
        emit(project, view, ViewChange::Filter);
    }
}

/// Numbers for rows that have none of their own. A row keeps its number as long as the editor is loaded.
#[derive(Debug)]
struct RowIds<K>(Mutex<Known<K>>);

#[derive(Debug)]
struct Known<K> {
    ids: HashMap<K, u32>,
    rows: HashMap<u32, K>,
}

impl<K> Default for RowIds<K> {
    fn default() -> Self {
        Self(Mutex::new(Known { ids: HashMap::new(), rows: HashMap::new() }))
    }
}

impl<K: Clone + Eq + Hash> RowIds<K> {
    fn id(&self, project: &Project, key: &K) -> u32 {
        let mut known = self.0.lock();
        if let Some(id) = known.ids.get(key) {
            return *id;
        }
        let id = project.new_id();
        known.ids.insert(key.clone(), id);
        known.rows.insert(id, key.clone());
        id
    }

    fn of(&self, id: u32) -> Option<K> {
        self.0.lock().rows.get(&id).cloned()
    }
}
