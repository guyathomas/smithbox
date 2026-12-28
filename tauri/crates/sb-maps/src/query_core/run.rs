use std::collections::{BTreeMap, HashMap};
use std::num::NonZeroUsize;
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{mpsc, Arc};
use std::thread;

use sb_containers::ReadOptions;
use sb_contract::{AppError, ErrorCode, InFile, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::Text;

use super::entry::{listed, Entry, EntryKey, Listed, ModelAliases, OpenEntry, Titles};
use super::fields::{EntryFields, FieldNames, Layouts, QueryField};
use super::filter::{QueryFilter, QueryLevel};
use super::kept::{Keeper, KeptFields};
use super::source::{EditorMaps, Source, SourceData};
use crate::read::{MapFile, MapInfo};

/// More threads than this would hold too many maps in memory at once.
const MAX_THREADS: usize = 8;

/// Whether a search was cancelled is asked once for this many entries.
const CHECK_INTERVAL: usize = 64;

/// How a search or an edit says how far it is, and hears that it should stop: a [`TaskContext`], or `()` for neither.
pub trait Monitor: Sync {
    /// An error stops the work, and is what it ends with.
    fn check(&self) -> Result<()> {
        Ok(())
    }

    /// `done` of `all` maps.
    fn progress(&self, _done: usize, _all: usize) {}

    /// The map at hand.
    fn message(&self, _map: &str) {}
}

impl Monitor for () {}

impl Monitor for TaskContext {
    fn check(&self) -> Result<()> {
        self.check()
    }

    fn progress(&self, done: usize, all: usize) {
        // Whether it was cancelled is asked with `check`
        let _ = self.progress(done, all);
    }

    fn message(&self, map: &str) {
        self.message(map);
    }
}

/// What a search or an edit works with.
#[derive(Clone, Copy)]
pub struct MapAccess<'a> {
    pub project: &'a ProjectModel,
    pub names: &'a dyn FieldNames,
    /// `None` when no Map Editor is there. Its open maps are then searched as they are saved.
    pub editor: Option<&'a dyn EditorMaps>,
    pub options: &'a ReadOptions,
    pub text: &'a Text,
}

impl MapAccess<'_> {
    /// A map as it is saved. `None` if neither the project nor the game has its file: the list of maps isn't made from
    /// the files that are there.
    pub(super) fn read_saved(&self, map: &MapInfo) -> Result<Option<MapFile>> {
        let Some(data) = self.project.files.fs().try_read(&map.path)? else { return Ok(None) };
        let game = self.project.descriptor.project_type;
        MapFile::read(game, &data, self.options).in_file(map.path.as_str()).map(Some)
    }
}

/// What a search found: an entry, or a field of one (`MsbQueryMatch`). It holds on to nothing of the map.
#[derive(Debug, Clone)]
pub struct QueryMatch {
    pub map: Arc<MapInfo>,
    /// With an id if it was found in the Map Editor's copy.
    pub entry: EntryKey,
    /// `None` when entries were asked for.
    pub field: Option<QueryField>,
    /// `c1000_9000 <Soldier>  [Part: Enemy]`, and what matched.
    pub label: String,
    /// For a filter that [keeps them](QueryFilter::keep_fields).
    pub fields: Option<KeptFields>,
}

/// How a search ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchSummary {
    /// The matches that were handed over.
    pub count: usize,
    /// There are more than were asked for.
    pub truncated: bool,
    /// The maps that couldn't be read. The others were searched all the same.
    pub failed: Vec<MapFailure>,
}

/// A map that something went wrong with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapFailure {
    pub map: String,
    pub error: AppError,
}

/// Goes through the maps and hands over what the filter matches, in the order of the maps and their entries
/// (`MsbQueryRunner.Run`). Several maps are read at once, but `found` is called on this thread.
///
/// A map without a file has nothing to find. `max` is the most matches to hand over, or 0 for all. When it is
/// cancelled, it ends with an error after handing over what it had found until then.
pub fn search(
    access: &MapAccess,
    filter: &dyn QueryFilter,
    sources: &[Source],
    max: usize,
    monitor: &dyn Monitor,
    found: &mut dyn FnMut(QueryMatch),
) -> Result<SearchSummary> {
    let game = access.project.descriptor.project_type;
    if !MapFile::is_supported(game) {
        return Err(AppError::unsupported(format!("Maps of {game:?} can't be read")));
    }
    let shared = Shared {
        access,
        filter,
        titles: Titles::new(access.text),
        sources,
        next: AtomicUsize::new(0),
        stop: AtomicBool::new(false),
        limit: if max == 0 { usize::MAX } else { max.saturating_add(1) },
        monitor,
    };
    let mut output = Output { max, found, summary: SearchSummary::default() };
    let cores = thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let threads = cores.min(MAX_THREADS).min(sources.len());

    thread::scope(|scope| {
        let (sender, results) = mpsc::channel();
        for _ in 0..threads {
            let (sender, shared) = (sender.clone(), &shared);
            scope.spawn(move || Worker::new(shared).run(&sender));
        }
        drop(sender);
        let result = output.collect(results, sources, monitor);
        shared.stop.store(true, Relaxed);
        result
    })?;
    Ok(output.summary)
}

/// What the threads of a search share.
struct Shared<'a> {
    access: &'a MapAccess<'a>,
    filter: &'a dyn QueryFilter,
    titles: Titles,
    sources: &'a [Source],
    /// The position of the next map to search.
    next: AtomicUsize,
    /// Nobody waits for more results.
    stop: AtomicBool,
    /// No map needs to give more matches than this.
    limit: usize,
    monitor: &'a dyn Monitor,
}

/// What a map gave. Also with an error, there can be matches.
struct MapResult {
    index: usize,
    matches: Vec<QueryMatch>,
    error: Option<AppError>,
}

/// Hands the results over in the order of the maps.
struct Output<'a> {
    max: usize,
    found: &'a mut dyn FnMut(QueryMatch),
    summary: SearchSummary,
}

impl Output<'_> {
    fn collect(&mut self, results: mpsc::Receiver<MapResult>, sources: &[Source], monitor: &dyn Monitor) -> Result<()> {
        // Those that came before the ones of an earlier map
        let mut waiting = BTreeMap::new();
        let mut next = 0;
        for (done, result) in results.into_iter().enumerate() {
            waiting.insert(result.index, result);
            while let Some(result) = waiting.remove(&next) {
                if !self.hand_over(result.matches) {
                    return Ok(());
                }
                if let Some(error) = result.error {
                    let map = sources.get(next).map(|source| source.map.name.clone()).unwrap_or_default();
                    self.fail(map, error)?;
                }
                next += 1;
            }
            monitor.progress(done + 1, sources.len());
        }
        Ok(())
    }

    /// Gives false once there are more than were asked for.
    fn hand_over(&mut self, matches: Vec<QueryMatch>) -> bool {
        for found in matches {
            if self.max > 0 && self.summary.count >= self.max {
                self.summary.truncated = true;
                return false;
            }
            self.summary.count += 1;
            (self.found)(found);
        }
        true
    }

    fn fail(&mut self, map: String, error: AppError) -> Result<()> {
        if error.code == ErrorCode::Cancelled {
            return Err(error);
        }
        self.summary.failed.push(MapFailure { map, error });
        Ok(())
    }
}

/// One of the threads of a search. What it learns of types and models helps with its next maps.
struct Worker<'a> {
    shared: &'a Shared<'a>,
    layouts: Layouts<'a>,
    aliases: ModelAliases<'a>,
    keeper: Keeper,
}

impl<'a> Worker<'a> {
    fn new(shared: &'a Shared<'a>) -> Self {
        Self {
            shared,
            layouts: Layouts::new(shared.access.names, shared.filter.name_tests()),
            aliases: ModelAliases::new(&shared.access.project.aliases),
            keeper: Keeper::default(),
        }
    }

    fn run(mut self, results: &mpsc::Sender<MapResult>) {
        while !self.shared.stop.load(Relaxed) {
            let index = self.shared.next.fetch_add(1, Relaxed);
            let Some(source) = self.shared.sources.get(index) else { return };
            let mut matches = Vec::new();
            let result = self.shared.monitor.check().and_then(|()| self.search_map(source, &mut matches));
            if results.send(MapResult { index, matches, error: result.err() }).is_err() {
                return;
            }
        }
    }

    fn search_map(&mut self, source: &Source, matches: &mut Vec<QueryMatch>) -> Result<()> {
        let Shared { access, filter, monitor, .. } = self.shared;
        monitor.message(&source.map.name);
        if !filter.match_map(&source.map.name, &source.map.alias) {
            return Ok(());
        }
        let map = match (&source.from, access.editor) {
            (SourceData::Open, Some(editor)) => {
                let mut result = Ok(());
                let is_open = editor.with_entries(&source.map.name, &mut |open| {
                    result = self.search_entries(&source.map, numbered(open), matches);
                });
                if is_open {
                    return result;
                }
                // It was closed in the meantime
                self.read(&source.map)
            }
            (SourceData::Snapshot(snapshot), _) => {
                MapFile::read(access.project.descriptor.project_type, &snapshot.bytes, access.options)
                    .map(Some)
                    .map_err(|error| self.explain(&source.map, error))
            }
            _ => self.read(&source.map),
        }?;
        map.map_or(Ok(()), |map| self.search_entries(&source.map, listed(&map), matches))
    }

    /// `None` for a map without a file.
    fn read(&self, map: &MapInfo) -> Result<Option<MapFile>> {
        self.shared.access.read_saved(map).map_err(|error| self.explain(map, error))
    }

    fn explain(&self, map: &MapInfo, error: AppError) -> AppError {
        let message = (self.shared.access.text)("MAP_SearchTool_Map_Failed", &[&map.name]);
        let reason = match &error.details {
            Some(details) => format!("{}\n{details}", error.message),
            None => error.message.clone(),
        };
        AppError { message, ..error }.with_details(reason)
    }

    fn search_entries<'e>(
        &mut self,
        map: &Arc<MapInfo>,
        entries: impl Iterator<Item = Listed<'e>>,
        matches: &mut Vec<QueryMatch>,
    ) -> Result<()> {
        // Count every sibling, including those excluded by the filter. A saved file has
        // no persistent object IDs to distinguish entries with the same type and name.
        let keep_counts = self.shared.filter.keep_fields();
        let mut counts = HashMap::new();
        for (count, entry) in entries.enumerate() {
            if count % CHECK_INTERVAL == 0 {
                self.shared.monitor.check()?;
                if self.shared.stop.load(Relaxed) {
                    return Ok(());
                }
            }
            if keep_counts && entry.id.is_none() {
                *counts.entry((entry.category, entry.object.kind().name, entry.object.name())).or_insert(0) += 1;
            }
            if matches.len() < self.shared.limit {
                self.search_entry(map, entry, matches);
            }
            if matches.len() >= self.shared.limit {
                matches.truncate(self.shared.limit);
                if !keep_counts {
                    break;
                }
            }
        }
        if !counts.is_empty() {
            for found in matches {
                let key = &mut found.entry;
                key.occurrences = counts.get(&(key.category, key.type_name, key.name.as_str())).copied();
            }
        }
        Ok(())
    }

    fn search_entry(&mut self, map: &Arc<MapInfo>, entry: Listed, matches: &mut Vec<QueryMatch>) {
        let Shared { filter, titles, .. } = self.shared;
        let Listed { category, index, id, object } = entry;
        let alias = self.aliases.of(category, object);
        let (type_name, name) = (object.kind().name, object.name());
        let entry = Entry { category, index, type_name, name, alias: &alias, id, object };
        if !filter.match_entry(&entry) {
            return;
        }
        let key = || EntryKey {
            category,
            index,
            type_name,
            name: name.to_owned(),
            alias: alias.clone(),
            id,
            occurrences: None,
        };
        let mut fields = EntryFields { entry: object, layouts: &mut self.layouts };

        if filter.level() == QueryLevel::Entry {
            let shown =
                if filter.needs_fields() { filter.match_fields(&entry, &mut fields) } else { Some(String::new()) };
            let Some(shown) = shown else { return };
            let mut label = titles.label(&entry);
            if !shown.is_empty() {
                label.push_str("  ");
                label.push_str(&shown);
            }
            let fields = filter.keep_fields().then(|| self.keeper.keep(&mut fields));
            matches.push(QueryMatch { map: map.clone(), entry: key(), field: None, label, fields });
            return;
        }

        let mut label = None;
        fields.visit(&mut |field| {
            if filter.match_field(&entry, field) {
                let field = field.to_owned();
                let entry_label = label.get_or_insert_with(|| titles.label(&entry));
                let label = format!("{entry_label}  {}", field.label());
                matches.push(QueryMatch { map: map.clone(), entry: key(), field: Some(field), label, fields: None });
            }
            ControlFlow::Continue(())
        });
    }
}

/// The entries of an open map with their positions in their lists.
fn numbered<'e>(open: &'e [OpenEntry<'e>]) -> impl Iterator<Item = Listed<'e>> {
    let mut counts = [0; 3];
    open.iter().map(move |entry| {
        let count = &mut counts[entry.category as usize];
        *count += 1;
        Listed { category: entry.category, index: *count - 1, id: Some(entry.id), object: entry.object }
    })
}
