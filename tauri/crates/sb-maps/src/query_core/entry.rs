use std::collections::HashMap;
use std::sync::Arc;

use sb_fields::Value;
use sb_io::encoding::to_lower_invariant;
use sb_msb::{MsbEntry, MsbParam};
use sb_project::project_model::{AliasType, Aliases};
use sb_project::vfs::Text;
use serde::{Deserialize, Serialize};

use crate::read::{entries, MapFile};

/// The lists of a map that are searched (`MsbEntityType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Category {
    Part,
    Region,
    Event,
}

impl Category {
    /// In the order of a search.
    pub const ALL: [Self; 3] = [Self::Part, Self::Region, Self::Event];

    /// The list of a map with these entries.
    pub fn param(self, map: &MapFile) -> &dyn MsbParam {
        match self {
            Self::Part => map.parts(),
            Self::Region => map.regions(),
            Self::Event => map.events(),
        }
    }

    pub fn param_mut(self, map: &mut MapFile) -> &mut dyn MsbParam {
        match self {
            Self::Part => map.parts_mut(),
            Self::Region => map.regions_mut(),
            Self::Event => map.events_mut(),
        }
    }

    /// The C# name of the list.
    pub(super) fn list(self) -> &'static str {
        match self {
            Self::Part => "Parts",
            Self::Region => "Regions",
            Self::Event => "Events",
        }
    }

    pub fn title(self, text: &Text) -> String {
        let key = match self {
            Self::Part => "MAP_SearchTool_Category_Part",
            Self::Region => "MAP_SearchTool_Category_Region",
            Self::Event => "MAP_SearchTool_Category_Event",
        };
        text(key, &[])
    }
}

/// An entry as it is searched (`MsbQueryEntry`).
#[derive(Clone, Copy)]
pub struct Entry<'a> {
    pub category: Category,
    /// The position among the entries of the category.
    pub index: usize,
    /// The C# class without what it is in, such as `Enemy`.
    pub type_name: &'static str,
    pub name: &'a str,
    /// What people call the character, asset or map piece that a part places. Empty without one.
    pub alias: &'a str,
    /// What the Map Editor knows it as, if the map is open there.
    pub id: Option<u32>,
    pub object: &'a dyn MsbEntry,
}

/// What is needed to find an entry again, without holding on to its map.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EntryKey {
    pub category: Category,
    pub index: usize,
    pub type_name: &'static str,
    pub name: String,
    pub alias: Arc<str>,
    pub id: Option<u32>,
    /// Number of same-type, same-name entries in a saved map reviewed for mass editing.
    /// A live entry has its own ID and an ordinary navigation result needs no count.
    pub occurrences: Option<usize>,
}

impl EntryKey {
    /// The entry as lists show it, without what a search matched (`MsbQueryRunner.GetEntryLabel`).
    pub fn label(&self, text: &Text) -> String {
        label(&self.name, &self.alias, &self.category.title(text), self.type_name)
    }
}

/// The name of an entry, the alias of its model and its type.
fn label(name: &str, alias: &str, title: &str, type_name: &str) -> String {
    match alias.is_empty() {
        true => format!("{name}  [{title}: {type_name}]"),
        false => format!("{name} <{alias}>  [{title}: {type_name}]"),
    }
}

/// An entry on its way through a search or an edit.
#[derive(Clone, Copy)]
pub(super) struct Listed<'a> {
    pub category: Category,
    pub index: usize,
    pub id: Option<u32>,
    pub object: &'a dyn MsbEntry,
}

/// The parts, regions and events of a map file, in this order.
pub(super) fn listed(map: &MapFile) -> impl Iterator<Item = Listed<'_>> {
    Category::ALL.into_iter().flat_map(|category| {
        let list = entries(category.param(map)).enumerate();
        list.map(move |(index, object)| Listed { category, index, id: None, object })
    })
}

/// The aliases of the models that were met. Many parts share few models.
pub(super) struct ModelAliases<'a> {
    aliases: &'a Aliases,
    by_model: HashMap<String, Arc<str>>,
    none: Arc<str>,
}

impl<'a> ModelAliases<'a> {
    pub fn new(aliases: &'a Aliases) -> Self {
        Self { aliases, by_model: HashMap::new(), none: "".into() }
    }

    /// Empty for entries other than parts (`MsbQueryMatcher.GetAlias`).
    pub fn of(&mut self, category: Category, entry: &dyn MsbEntry) -> Arc<str> {
        if category != Category::Part {
            return self.none.clone();
        }
        match sb_fields::get(entry, "ModelName") {
            Ok(Value::String(model)) if !model.is_empty() => self.of_model(&model),
            _ => self.none.clone(),
        }
    }

    fn of_model(&mut self, model: &str) -> Arc<str> {
        const TYPES: [AliasType; 3] = [AliasType::Characters, AliasType::Assets, AliasType::MapPieces];
        let model = to_lower_invariant(model);
        if let Some(alias) = self.by_model.get(&model) {
            return alias.clone();
        }
        let alias = TYPES.into_iter().find_map(|kind| self.aliases.name(kind, &model));
        let alias = alias.map_or_else(|| self.none.clone(), Arc::from);
        self.by_model.insert(model, alias.clone());
        alias
    }
}

/// The names of the categories in the user's language.
pub(super) struct Titles([String; 3]);

impl Titles {
    pub fn new(text: &Text) -> Self {
        Self(Category::ALL.map(|category| category.title(text)))
    }

    /// As [`EntryKey::label`].
    pub fn label(&self, entry: &Entry) -> String {
        let [part, region, event] = &self.0;
        let title = match entry.category {
            Category::Part => part,
            Category::Region => region,
            Category::Event => event,
        };
        label(entry.name, entry.alias, title, entry.type_name)
    }
}

/// First position and number of occurrences for each name.
type Names<'a> = HashMap<(Category, &'static str, &'a str), (usize, usize)>;

/// Finds entries again in a map that may have changed since. Made once for many of them.
pub struct Resolver<'a> {
    lists: [Vec<(Option<u32>, &'a dyn MsbEntry)>; 3],
    by_id: HashMap<u32, (Category, usize)>,
    by_name: Option<Names<'a>>,
}

/// An entry that was found again.
#[derive(Clone, Copy)]
pub struct Resolved<'a> {
    pub index: usize,
    /// What the Map Editor knows it as, in a map that is open there.
    pub id: Option<u32>,
    pub object: &'a dyn MsbEntry,
}

impl<'a> Resolver<'a> {
    pub fn new(map: &'a MapFile) -> Self {
        Self::from_listed(listed(map))
    }

    /// For the entries that the Map Editor lends.
    pub fn of_open(open: &[OpenEntry<'a>]) -> Self {
        let list = |entry: &OpenEntry<'a>| Listed {
            category: entry.category,
            index: 0,
            id: Some(entry.id),
            object: entry.object,
        };
        Self::from_listed(open.iter().map(list))
    }

    fn from_listed(entries: impl Iterator<Item = Listed<'a>>) -> Self {
        let mut resolver = Self { lists: Default::default(), by_id: HashMap::new(), by_name: None };
        for Listed { category, id, object, .. } in entries {
            let list = &mut resolver.lists[category as usize];
            if let Some(id) = id {
                resolver.by_id.insert(id, (category, list.len()));
            }
            list.push((id, object));
        }
        resolver
    }

    /// The entry with the id if the map is open and still has it, or else the one at the same position with the same
    /// name and type, or else the first with that name and type (`MsbQueryRunner.TryResolve`).
    pub fn resolve(&mut self, key: &EntryKey) -> Option<Resolved<'a>> {
        if let Some((category, index)) = key.id.and_then(|id| self.by_id.get(&id)) {
            return self.at(*category, *index);
        }
        let is_same = |found: &Resolved| found.object.name() == key.name && found.object.kind().name == key.type_name;
        self.at(key.category, key.index).filter(is_same).or_else(|| {
            let (index, _) = *self.names().get(&(key.category, key.type_name, key.name.as_str()))?;
            self.at(key.category, index)
        })
    }

    /// A write may follow a unique entry that moved. Never let navigation's first-name
    /// fallback turn a missing live ID or a changed group of duplicates into another target.
    pub(super) fn for_write(&mut self, key: &EntryKey) -> Option<Resolved<'a>> {
        let row = self.resolve(key)?;
        if row.object.name() != key.name || row.object.kind().name != key.type_name {
            return None;
        }
        if let Some(id) = key.id {
            return (row.id == Some(id)).then_some(row);
        }
        if let Some(reviewed) = key.occurrences {
            let (_, count) = *self.names().get(&(key.category, key.type_name, key.name.as_str()))?;
            if count != reviewed || (count > 1 && row.index != key.index) {
                return None;
            }
        }
        Some(row)
    }

    fn at(&self, category: Category, index: usize) -> Option<Resolved<'a>> {
        let (id, object) = *self.lists[category as usize].get(index)?;
        Some(Resolved { index, id, object })
    }

    fn names(&mut self) -> &Names<'a> {
        self.by_name.get_or_insert_with(|| {
            let mut names = HashMap::new();
            for (category, list) in Category::ALL.into_iter().zip(&self.lists) {
                for (index, (_, object)) in list.iter().enumerate() {
                    names.entry((category, object.kind().name, object.name())).or_insert((index, 0)).1 += 1;
                }
            }
            names
        })
    }
}

/// An entry of a map that is open in the Map Editor.
#[derive(Clone, Copy)]
pub struct OpenEntry<'a> {
    pub category: Category,
    /// Belongs to this entry alone for as long as the project is open.
    pub id: u32,
    pub object: &'a dyn MsbEntry,
}
