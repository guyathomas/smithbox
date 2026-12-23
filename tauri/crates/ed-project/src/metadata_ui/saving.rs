//! Files that are written again keep what isn't ours: keys of entries that this program doesn't know, and entries that it
//! never loaded, such as those another program added. C# drops both.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ed_param::assets::{read_json, ParamEnum};
use sb_contract::{AppError, DocId, InFile, Project, ProjectType, Result, SaveReport, SaveScope, TaskContext};
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{names, AliasEntry, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_settings::settings::write_file;
use sb_settings::{json, Assets, Localization};
use serde_json::{Map, Value};

use super::model::{text, Entry, EntryList, Item, ListKind, Metadata, Page, Place, UnknownKeys};

type Object = Map<String, Value>;

/// The options of an enum in the file that comes with the program, by the name of that file in lower case.
pub type Shipped = HashMap<String, Arc<HashSet<String>>>;

/// For the enums that the project has a file of its own for: options that such a file lacks were deleted there, maybe long
/// ago. It reads them when the project opens, not when it saves, since the program of a developer may have its data in the
/// very folder that it saves to. Call it outside a lock.
pub fn read_shipped(model: &ProjectModel) -> Shipped {
    let folder = folder_of(model.descriptor.project_type, Page::Enums);
    let files = VfsPath::new(&format!("/.smithbox/{folder}")).and_then(|path| model.files.project().list(&path));
    let files = files.unwrap_or_else(|error| {
        tracing::warn!("{error}");
        Vec::new()
    });
    let options = |name: &str| {
        let path = Assets::path(&format!("{}/{name}", folder.trim_start_matches("Assets/")));
        let shipped: ParamEnum = read_json(&fs::read(path).ok()?).ok()?;
        Some(Arc::new(shipped.options.into_iter().map(|option| option.key).collect()))
    };
    let files = files.into_iter().filter(|file| !file.is_folder);
    files.filter_map(|file| Some((to_lower_invariant(&file.name), options(&file.name)?))).collect()
}

fn folder_of(game: ProjectType, page: Page) -> String {
    let game = game.folder();
    match page {
        Page::Aliases => format!("Assets/Aliases/{game}"),
        Page::Enums => format!("Assets/PARAM/{game}/Param Enums"),
    }
}

/// The folder of a page's files, under that of the game's data in the project or in the source of the program.
pub fn folder(project: &Project, page: Page) -> Result<String> {
    Ok(folder_of(project.parts.get::<ProjectModel>()?.descriptor.project_type, page))
}

/// A project is for one game, so its aliases are in no folder for it.
pub fn project_folder(project: &Project, page: Page) -> Result<String> {
    Ok(match page {
        Page::Aliases => ".smithbox/Assets/Aliases".to_owned(),
        Page::Enums => format!(".smithbox/{}", folder(project, page)?),
    })
}

fn file_name(list: &EntryList) -> Result<String> {
    match &list.kind {
        ListKind::Aliases(alias_type) => Ok(format!("{}.json", alias_type.name())),
        ListKind::Enum { key, .. } if names::is_safe_file_name(key) => Ok(format!("{key}.json")),
        ListKind::Enum { key, .. } => Err(AppError::invalid(format!("No file can have the name of the enum {key}"))),
    }
}

/// Fails for a list that must not be edited or saved.
pub fn check_writable(project: &Project, list: &EntryList) -> Result<()> {
    match list.kind {
        ListKind::Aliases(of) if project.parts.get::<ProjectModel>()?.aliases.is_protected(of) => {
            Err(AppError::refused(text(project, "META_Protected")))
        }
        _ => Ok(()),
    }
}

/// The files for `Editor::save`. The page of the aliases always writes the type it shows, as in C#, also when nothing in it
/// changed. C# then writes all enums, which hides later changes to those that come with the program; here it's only the
/// changed ones.
pub fn pending_files(project: &Project, scope: SaveScope) -> Result<Vec<PendingFile>> {
    let metadata = Metadata::of(project)?;
    let unsaved = |list: &&EntryList| project.documents().is_unsaved(list.doc);
    let lists: Vec<_> = match scope {
        SaveScope::All => Page::ALL.into_iter().flat_map(|page| metadata.lists(page)).filter(unsaved).collect(),
        SaveScope::Current { view } => match Page::of_view(view) {
            Some(Page::Aliases) => metadata.shown(Page::Aliases).into_iter().collect(),
            Some(Page::Enums) => metadata.lists(Page::Enums).filter(unsaved).collect(),
            None => return Err(AppError::invalid(format!("There is no page {view}"))),
        },
    };
    lists.into_iter().map(|list| pending_file(project, list)).collect()
}

pub(super) fn pending_file(project: &Project, list: &EntryList) -> Result<PendingFile> {
    let folder = project_folder(project, list.page())?;
    let paths = || {
        check_writable(project, list)?;
        let path = VfsPath::new(&format!("/{folder}/{}", file_name(list)?))?;
        let copy = path.with_suffix(".bak")?;
        Ok((path, copy))
    };
    let (path, copy) = match paths() {
        Ok(paths) => paths,
        Err(error) => return Ok(PendingFile::failed(list.name(project), vec![list.doc], error)),
    };
    let new = Content::new(list, Place::Project);
    let written = new.written(project, list.page());
    let (name, paths) = (path.relative().to_owned(), vec![path.clone(), copy.clone()]);
    let write = move |files: &SaveFiles| {
        let old = files.files().project().try_read(&path)?;
        let (data, is_readable) = new.bytes(old.as_deref())?;
        if let Some(old) = old.filter(|_| !is_readable) {
            // Loading may have made the copy, and kept an older one beside it that a second copy would push out
            if files.files().project().try_read(&copy)?.as_deref() != Some(&*old) {
                files.write(&copy, &old)?;
            }
        }
        files.write(&path, &data)
    };
    Ok(PendingFile::new(name, vec![list.doc], paths, write).on_saved(written))
}

/// Writes to the source of Smithbox in `repo`, for its developers: the shown aliases, or the enums that are different there.
/// They then count as saved, as in C#.
pub fn save_base(cx: &TaskContext, page: Page, repo: &Path) -> Result<SaveReport> {
    let data = repo.join("src").join("Smithbox.Data");
    if !data.is_dir() {
        let words = cx.shared().get::<Localization>();
        return Err(AppError::invalid(words.format("META_Not_The_Repo", &[&repo.display().to_string()])));
    }
    let report = sb_edit::save(cx, |project| {
        let metadata = Metadata::of(project)?;
        let folder = data.join(folder(project, page)?);
        let lists: Vec<_> = match page {
            Page::Aliases => metadata.shown(page).into_iter().collect(),
            Page::Enums => metadata.lists(page).collect(),
        };
        let file = |list: &EntryList| match check_writable(project, list).and(file_name(list)) {
            Ok(name) => {
                let shipped = metadata.shipped.get(&to_lower_invariant(&name)).cloned().unwrap_or_default();
                Some(base_file(project, list, folder.join(name), shipped))
            }
            // What nobody changed isn't a failure
            Err(error) if project.documents().is_unsaved(list.doc) => {
                Some(PendingFile::failed(list.name(project), vec![list.doc], error))
            }
            Err(_) => None,
        };
        Ok(lists.into_iter().filter_map(file).collect())
    })?;
    report.warnings.iter().for_each(|warning| tracing::warn!("{warning}"));
    Ok(report)
}

fn base_file(project: &Project, list: &EntryList, path: PathBuf, shipped: Arc<HashSet<String>>) -> PendingFile {
    let new = Content { shipped, ..Content::new(list, Place::Base) };
    let written = new.written(project, list.page());
    let name = path.display().to_string();
    let write = move |_: &SaveFiles| {
        let old = match fs::read(&path) {
            Ok(old) => Some(old),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error).in_file(&path),
        };
        // That folder has its history in git, so there is no need for a copy
        let (data, _) = new.bytes(old.as_deref())?;
        if old.is_some_and(|old| is_same(&old, &data)) {
            return Ok(());
        }
        write_file(&path, &data)
    };
    PendingFile::new(name, vec![list.doc], Vec::new(), write).on_saved(written)
}

fn is_same(old: &[u8], new: &[u8]) -> bool {
    let read = |data| json::from_str::<Value>(&json::decode(data)).ok();
    read(old).is_some_and(|old| Some(old) == read(new))
}

/// A list as it was when the save began.
struct Content {
    doc: DocId,
    kind: ListKind,
    place: Place,
    was: Arc<Vec<Item>>,
    now: Arc<Vec<Item>>,
    unknown: UnknownKeys,
    /// For the source: see [`read_shipped`]. Those that aren't on the page go. Any others were added by somebody else.
    shipped: Arc<HashSet<String>>,
}

impl Content {
    fn new(list: &EntryList, place: Place) -> Self {
        let mut now = list.items.clone();
        if list.page() == Page::Aliases {
            super::sort(&mut now, |item| &item.entry);
        }
        Self {
            doc: list.doc,
            kind: list.kind.clone(),
            place,
            was: list.written[place as usize].clone(),
            now: Arc::new(now),
            unknown: list.unknown.clone(),
            shipped: Arc::default(),
        }
    }

    /// Run it when they are in the file.
    fn written(&self, project: &Project, page: Page) -> impl FnOnce(&mut Project) + Send + 'static {
        let (doc, place, now) = (self.doc, self.place, self.now.clone());
        let message = text(
            project,
            match (page, place) {
                (Page::Aliases, Place::Project) => "META_AliasMenu_Saved_Project_Aliases",
                (Page::Aliases, Place::Base) => "META_AliasMenu_Saved_Base_Aliases",
                (Page::Enums, Place::Project) => "META_EnumMenu_Saved_Project_Aliases",
                (Page::Enums, Place::Base) => "META_EnumMenu_Saved_Base_Aliases",
            },
        );
        move |project| {
            if let Ok(metadata) = project.parts.get_mut::<Metadata>() {
                metadata.set_written(doc, place, now);
            }
            tracing::info!("{message}");
        }
    }

    /// The new file, and whether the old one could be read. If not, nothing of it is in the new one.
    fn bytes(&self, old: Option<&[u8]>) -> Result<(Vec<u8>, bool)> {
        let old = match old {
            None => Some((Object::new(), Vec::new())),
            Some(old) => self.parts(old),
        };
        let is_readable = old.is_some();
        let (mut file, entries) = old.unwrap_or_default();
        let entries = Value::from_iter(self.merge(entries)?);
        let new = match &self.kind {
            ListKind::Aliases(_) => entries,
            ListKind::Enum { key, names } => {
                file.shift_remove("Key");
                // They can't be edited here
                let theirs = file.shift_remove("Names").filter(|_| self.place == Place::Project);
                let names = theirs.map_or_else(|| serde_json::to_value(names), Ok)?;
                let ours = [("Key", key.as_str().into()), ("Names", names), ("Options", entries)];
                ours.into_iter().map(|(key, value)| (key.to_owned(), value)).chain(file).collect()
            }
        };
        Ok((json::to_string(&new, json::Encoder::Relaxed)?.into_bytes(), is_readable))
    }

    /// What is around the entries, and the entries. `None` when it isn't such a file, or can't be loaded: one value of another
    /// type is enough for that, and a new file that kept it couldn't be loaded either.
    fn parts(&self, data: &[u8]) -> Option<(Object, Vec<Object>)> {
        let text = json::decode(data);
        let file: Value = json::from_str(&text).ok()?;
        if file.is_null() {
            return Some((Object::new(), Vec::new()));
        }
        let loads = match self.kind {
            ListKind::Aliases(_) => json::from_str::<Vec<Option<AliasEntry>>>(&text).is_ok(),
            ListKind::Enum { .. } => read_json::<ParamEnum>(data).is_ok(),
        };
        if !loads {
            return None;
        }
        let (file, entries) = match (&self.kind, file) {
            (ListKind::Aliases(_), Value::Array(entries)) => (Object::new(), entries),
            (ListKind::Enum { key, .. }, Value::Object(mut file)) if file.get("Key") == Some(&Value::from(&**key)) => {
                let entries = match file.shift_remove("Options") {
                    Some(Value::Array(entries)) => entries,
                    None | Some(Value::Null) => Vec::new(),
                    Some(_) => return None,
                };
                (file, entries)
            }
            _ => return None,
        };
        let entries = entries.into_iter().filter(|entry| !entry.is_null()).map(|entry| match entry {
            Value::Object(entry) => Some(entry),
            _ => None,
        });
        Some((file, entries.collect::<Option<_>>()?))
    }

    /// The entries for the new file from those of the old one.
    fn merge(&self, file: Vec<Object>) -> Result<Vec<Object>> {
        let is_alias = matches!(self.kind, ListKind::Aliases(_));
        let id_key = if is_alias { "ID" } else { "Key" };
        let id = |entry: &Object| entry.get(id_key).and_then(Value::as_str).unwrap_or_default().to_owned();

        // Those we know, by what their id was in the file. Several can have the same
        let mut known: HashMap<&str, VecDeque<&Item>> = HashMap::with_capacity(self.was.len());
        for item in &*self.was {
            known.entry(item.entry.id()).or_default().push_back(item);
        }
        let mut found = HashMap::with_capacity(file.len());
        let mut others = Vec::new();
        for entry in file {
            match known.get_mut(&*id(&entry)).map(VecDeque::pop_front) {
                Some(Some(item)) => drop(found.insert(item.id, (entry, &*item.entry))),
                // Only the first alias with an id is ever loaded
                Some(None) if is_alias => {}
                _ => others.push(Some(entry)),
            }
        }
        let mut others_by_id = HashMap::new();
        for (index, entry) in others.iter().enumerate() {
            others_by_id.entry(entry.as_ref().map(id).unwrap_or_default()).or_insert(index);
        }

        let mut unknown = self.unknown.lock();
        let mut new = Vec::with_capacity(self.now.len() + others.len());
        for item in &*self.now {
            let (theirs, was) = match found.remove(&item.id) {
                Some((entry, was)) => (Some(entry), Some(was)),
                // Added here and there
                None => (others_by_id.remove(item.entry.id()).and_then(|index| others[index].take()), None),
            };
            // An undo has brought it back since it was deleted from the file
            let theirs = theirs.or_else(|| unknown.get(&item.id).cloned()).unwrap_or_default();
            let was = was.filter(|_| self.place == Place::Project);
            let (entry, rest) = merge_entry(&item.entry, was, theirs)?;
            if !rest.is_empty() {
                unknown.insert(item.id, rest);
            }
            new.push(entry);
        }
        for (id, (theirs, was)) in found {
            let (_, rest) = merge_entry(was, None, theirs)?;
            if !rest.is_empty() {
                unknown.insert(id, rest);
            }
        }
        let is_first = new.len();
        new.extend(others.into_iter().flatten().filter(|entry| !self.shipped.contains(&id(entry))));
        if is_alias && is_first < new.len() {
            new.sort_by_cached_key(|entry| ById(id(entry)));
        }
        Ok(new)
    }
}

/// An entry with the keys that only the file has, and those keys. The file also keeps the values that weren't edited since
/// they `were` read from it, as another program may have changed them.
fn merge_entry(now: &Entry, was: Option<&Entry>, mut file: Object) -> Result<(Object, Object)> {
    let was = was.map(to_object).transpose()?;
    let mut new = to_object(now)?;
    for (key, value) in &mut new {
        let theirs = file.shift_remove(key);
        if was.as_ref().is_some_and(|was| was.get(key) == Some(&*value)) {
            *value = theirs.unwrap_or_else(|| value.take());
        }
    }
    // C# leaves them out when there are none
    if new.get(DESCRIPTIONS).and_then(Value::as_array).is_some_and(Vec::is_empty) {
        new.shift_remove(DESCRIPTIONS);
    }
    let rest = file.clone();
    new.extend(file);
    Ok((new, rest))
}

const DESCRIPTIONS: &str = "Descriptions";

/// With all keys that this program knows.
fn to_object(entry: &Entry) -> Result<Object> {
    let value = match entry {
        Entry::Alias(alias) => serde_json::to_value(alias)?,
        Entry::Option(option) => serde_json::to_value(option)?,
    };
    let Value::Object(mut object) = value else { return Err(AppError::internal("An entry isn't an object")) };
    if matches!(entry, Entry::Option(_)) {
        object.entry(DESCRIPTIONS).or_insert_with(|| Value::Array(Vec::new()));
    }
    Ok(object)
}

/// Sorts as the files of aliases are.
#[derive(PartialEq, Eq)]
struct ById(String);

impl Ord for ById {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        names::natural_order(&self.0, &other.0)
    }
}

impl PartialOrd for ById {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
