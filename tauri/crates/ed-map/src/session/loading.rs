//! Loads maps one after the other, or at once when that is asked for (`MapUniverse.LoadMap`, `ProcessLoadQueue`).
//!
//! A load is a task: it reads without a lock and then shows the map in one short step, which also starts the next one.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::{Arc, Weak};

use ed_param::bank::ParamBanks;
use sb_contract::event::ViewChange;
use sb_contract::list::SelectMode;
use sb_contract::{
    Answer, AppError, Call, ErrorCode, Host, Part, Project, ProjectType, Result, Shared, TaskContext, TaskId,
};
use sb_maps::read::{entity_id, find_map, MapFile, MapInfo, MapReader};
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::banks::{banks, guarded, MapSource, Publish};
use super::navigate::follow_link;
use super::offset::map_offset;
use super::open_map::SavedMap;
use super::selection::select;
use super::views::emit;
use super::{explained, MapSession, MapViews, Node, OpenMap};
use crate::companion::Fingerprint;
use crate::placement_rules::{move_map, place_in_world, place_waiting};

/// The task that reads a map. Only [`load_map`] starts it.
pub(super) const LOAD: &str = "map/load-file";

/// The maps that are being loaded, and those that wait for it.
#[derive(Default)]
pub struct MapLoads {
    /// Starts the tasks.
    host: Weak<Host>,
    views: BTreeMap<u32, ViewLoads>,
}

impl Part for MapLoads {}

/// The loads of a view. The count is of the maps since the last time that nothing was loading.
#[derive(Debug, Default)]
struct ViewLoads {
    running: Vec<Running>,
    queue: VecDeque<String>,
    started: usize,
    target: Option<Target>,
}

#[derive(Debug)]
struct Running {
    map: String,
    /// Tells a load from one for the same map in a project that was reloaded.
    ticket: u32,
    task: TaskId,
}

/// The map that is picked when all are loaded: that of the last request that wanted it.
#[derive(Debug)]
struct Target {
    map: String,
    /// The map that was picked at the request. When it is another one now, the user picked it since.
    picked_before: Option<String>,
    is_loaded: bool,
}

/// How a map is loaded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LoadOptions {
    /// Its root becomes the selection, and it becomes the picked map when all loads are over.
    pub select: bool,
    /// Doesn't wait for the maps that are loading, as for related maps.
    pub at_once: bool,
}

/// How far the loads of a view are. Empty when nothing is loading.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LoadProgress {
    pub done: u32,
    /// With those that are done and those that wait.
    pub total: u32,
    pub loading: Vec<String>,
    pub queued: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct LoadTask {
    pub view: u32,
    pub map: String,
    pub ticket: u32,
}

impl MapLoads {
    pub(super) fn new(host: &Arc<Host>) -> Self {
        Self { host: Arc::downgrade(host), ..Self::default() }
    }

    /// The maps that a view loads right now or has in its queue, with that view. `true` for those in a queue.
    pub fn pending(&self, shared: &Shared) -> Vec<(&str, u32, bool)> {
        let dead = self.dead(shared);
        let mut pending = Vec::new();
        for (view, loads) in &self.views {
            let running = loads.running.iter().filter(|load| !dead.contains(&load.ticket));
            pending.extend(running.map(|load| (load.map.as_str(), *view, false)));
            pending.extend(loads.queue.iter().map(|map| (map.as_str(), *view, true)));
        }
        pending
    }

    /// The maps that are being read right now, with their views.
    pub(super) fn running(&self, shared: &Shared) -> Vec<(u32, &str)> {
        let pending = self.pending(shared).into_iter();
        pending.filter(|(_, _, is_queued)| !is_queued).map(|(map, view, _)| (view, map)).collect()
    }

    pub fn progress(&self, shared: &Shared, view: u32) -> LoadProgress {
        let Some(loads) = self.views.get(&view) else { return LoadProgress::default() };
        let maps = |of_queue: bool| {
            let pending = self.pending(shared).into_iter();
            let here = pending.filter(|(_, other, is_queued)| (*other, *is_queued) == (view, of_queue));
            here.map(|(map, ..)| map.to_owned()).collect::<Vec<_>>()
        };
        let (loading, queued) = (maps(false), maps(true));
        LoadProgress {
            done: (loads.started - loading.len()) as u32,
            total: (loads.started + queued.len()) as u32,
            loading,
            queued,
        }
    }

    /// Whether any view loads a map or has one in its queue.
    pub(crate) fn is_busy(&self) -> bool {
        self.views.values().any(|loads| !loads.running.is_empty() || !loads.queue.is_empty())
    }

    /// Takes maps out of the queues, by their view and name. Gives the views that had them.
    pub(super) fn drop_queued(&mut self, is_dropped: impl Fn(u32, &str) -> bool) -> Vec<u32> {
        let mut changed = Vec::new();
        for (view, loads) in &mut self.views {
            let before = loads.queue.len();
            loads.queue.retain(|map| !is_dropped(*view, map));
            if loads.queue.len() != before {
                changed.push(*view);
            }
        }
        changed
    }

    /// A fallback for tasks that ended without a notification, for instance
    /// after a panic while installing the map.
    fn dead(&self, shared: &Shared) -> HashSet<u32> {
        let running: Vec<_> = self.views.values().flat_map(|loads| &loads.running).collect();
        if running.is_empty() {
            return HashSet::new();
        }
        let tasks = shared.tasks().list();
        let is_alive = |id| tasks.iter().any(|task| task.id == id && !task.state.is_finished());
        running.into_iter().filter(|load| !is_alive(load.task)).map(|load| load.ticket).collect()
    }
}

/// Loads a map into a view, or puts it in the queue when the view is loading another. One that is loading already isn't
/// loaded twice.
pub fn load_map(project: &mut Project, view: u32, name: &str, options: LoadOptions) -> Result<()> {
    if project.parts.get::<DiskWriters>().is_ok_and(|writers| writers.0.lock().contains(name)) {
        return Err(AppError::conflict(format!("{name} is being written")));
    }
    remove_dead(project)?;
    let words = project.shared.get::<Localization>();
    let picked_before = project.parts.get::<MapViews>()?.get(view)?.map().map(str::to_owned);
    if find_map(project.parts.get::<ProjectModel>()?, name).is_none() {
        return Err(AppError::not_found(words.format("MAP_Universe_Map_Load_No_MSB", &[&name])));
    }
    let is_open = project.parts.get::<MapSession>()?.find(name).is_some();
    let loads = project.parts.get_mut::<MapLoads>()?;
    let pending = loads.pending(&project.shared);
    let known = pending.into_iter().find(|(map, ..)| *map == name).map(|(_, view, is_queued)| (view, is_queued));
    let is_waiting = !options.at_once && loads.views.get(&view).is_some_and(|loads| !loads.running.is_empty());
    match known {
        // The C# loads it twice, and then has the objects of two copies
        Some((other, _)) if other != view => {
            return Err(AppError::refused(words.get("MAP_Universe_Log_Map_Already_Loading")));
        }
        None if is_open && is_waiting => return Ok(()),
        None if is_open => {
            return Err(AppError::conflict(words.format("MAP_Universe_Log_Map_Already_Loaded", &[&name])));
        }
        _ => {}
    }
    if !is_waiting {
        check_params(project)?;
    }

    if options.select {
        project.parts.get_mut::<MapViews>()?.cancel_jump();
    }
    let loads = project.parts.get_mut::<MapLoads>()?.views.entry(view).or_default();
    let target = options.select.then(|| Target { map: name.to_owned(), picked_before, is_loaded: false });
    let old_target = target.map(|target| loads.target.replace(target));
    match known {
        // One that waits doesn't have to any more
        Some((_, true)) if options.at_once => loads.queue.retain(|queued| queued != name),
        Some(_) => return Ok(()),
        None if is_waiting => {
            loads.queue.push_back(name.to_owned());
            tracing::info!("{}", words.format("MAP_Universe_Log_Map_Load_Queued", &[&name]));
            emit(project, view, ViewChange::Active);
            return Ok(());
        }
        None => {}
    }
    start(project, view, name).inspect_err(|_| {
        let loads = project.parts.get_mut::<MapLoads>().ok().and_then(|loads| loads.views.get_mut(&view));
        if let (Some(loads), Some(old)) = (loads, old_target) {
            loads.target = old;
        }
    })
}

/// Loads those of the maps that aren't open. `preferred`, or else the first, is loaded before the others and picked at
/// the end (`MapListView.LoadMaps`). One that can't be loaded doesn't stop the others. The answer is the first error.
pub fn load_maps(project: &mut Project, view: u32, names: &[String], preferred: Option<&str>) -> Result<()> {
    let session = project.parts.get::<MapSession>()?;
    let mut closed: Vec<_> = names.iter().map(String::as_str).filter(|name| session.find(name).is_none()).collect();
    let first = preferred.and_then(|preferred| closed.iter().position(|name| *name == preferred)).unwrap_or(0);
    if closed.is_empty() {
        return Ok(());
    }
    let first = closed.remove(first);
    let mut result = load_map(project, view, first, LoadOptions { select: true, at_once: false });
    for name in closed {
        let loaded = load_map(project, view, name, LoadOptions::default());
        if let (Err(_), Err(error)) = (&result, &loaded) {
            tracing::error!("{error}");
        }
        result = result.and(loaded);
    }
    result
}

/// Dark Souls II has the generators of its maps in params.
fn check_params(project: &Project) -> Result<()> {
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    if matches!(game, ProjectType::DS2 | ProjectType::DS2S) && !project.parts.contains::<ParamBanks>() {
        let words = project.shared.get::<Localization>();
        return Err(AppError::refused(words.get("MAP_Universe_Log_DS2_Params_Not_Ready_for_Map")));
    }
    Ok(())
}

/// Starts the task that reads a map.
fn start(project: &mut Project, view: u32, name: &str) -> Result<()> {
    let ticket = project.new_id();
    let loads = project.parts.get::<MapLoads>()?;
    let host = loads.host.upgrade().ok_or_else(|| AppError::not_loaded("The Map Editor isn't loaded"))?;
    let is_target = loads.views.get(&view).and_then(|loads| loads.target.as_ref()).is_some_and(|t| t.map == name);
    let args = serde_json::to_value(LoadTask { view, map: name.to_owned(), ticket })?;
    let answer = host.call(Call { name: LOAD.to_owned(), project: Some(project.id), args })?;
    let Answer::Json(task) = answer else { return Err(AppError::internal("A task has no number")) };
    let task = TaskId(serde_json::from_str(&task)?);

    let loads = project.parts.get_mut::<MapLoads>()?.views.entry(view).or_default();
    loads.running.push(Running { map: name.to_owned(), ticket, task });
    loads.started += 1;
    if is_target && project.parts.get::<MapViews>()?.pending.is_none() {
        // Whatever is selected when it is loaded was selected by the user since
        select(project, view, &[], SelectMode::Replace)?;
    }
    emit(project, view, ViewChange::Active);
    Ok(())
}

/// What was read of a map.
struct Loaded {
    info: MapInfo,
    file: MapFile,
    saved: SavedMap,
    offset: Node,
    files: Vec<Publish>,
}

/// The task: reads a map and shows it. What happens to it, the queue goes on.
pub(super) fn run(cx: &TaskContext, args: &LoadTask) -> Result<()> {
    let loaded = guarded(|| Ok(read(cx, args))).unwrap_or_else(|error| Err(failed(cx.shared(), args, error)));
    cx.uncancellable().edit(|project| finish(project, args, loaded))
}

/// No files have been read. Complete this ticket and wake the next load
/// before the cancelled task reports completion to observers.
pub(super) fn cancelled(cx: &TaskContext, args: &LoadTask) -> Result<()> {
    cx.uncancellable().edit(|project| finish(project, args, Err(AppError::cancelled())))
}

fn read(cx: &TaskContext, args: &LoadTask) -> Result<Loaded> {
    let (source, queued) = cx.read(|project| {
        let shared = &project.shared;
        let model = project.parts.get::<ProjectModel>()?.clone();
        let words = shared.get::<Localization>();
        let missing = || AppError::not_found(words.format("MAP_Universe_Map_Load_No_MSB", &[&args.map]));
        let map = find_map(&model, &args.map).ok_or_else(missing)?;
        let source =
            MapSource { map, model, settings: shared.get::<Settings>(), text: sb_core::app_host::text(shared) };
        Ok((source, project.parts.get::<MapLoads>()?.progress(shared, args.view).queued.len()))
    })?;
    cx.title(match queued {
        0 => (source.text)("MAP_List_Loading_Status", &[&args.map]),
        _ => (source.text)("MAP_List_Loading_Status_Queued", &[&args.map, &queued.to_string()]),
    });

    let reader = MapReader::new(&source.model, &source.settings, &source.text);
    let in_project = source.model.files.project().exists(&source.map.path);
    let (file, bytes) = reader.read_with_source(&source.map).map_err(|error| {
        tracing::error!(details = error.details.as_deref().unwrap_or_default(), "{error}");
        let message = (source.text)("MAP_Universe_Map_Load_No_MSB", &[&args.map]);
        explained(message, error)
    })?;
    let saved = SavedMap { bytes: Fingerprint::of(&bytes), in_project };
    drop(bytes);
    let banks = banks(cx.shared());
    let mut files = Vec::new();
    for (done, bank) in banks.iter().enumerate() {
        cx.progress(done + 1, banks.len() + 1)?;
        match guarded(|| bank.read(cx, &source)) {
            Ok(publish) => files.extend(publish),
            Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
            Err(error) => tracing::error!("{:?} of {}: {error}", bank.kind(), args.map),
        }
    }
    cx.check()?;
    let offset = map_offset(&file);
    Ok(Loaded { info: source.map, file, saved, offset, files })
}

fn failed(shared: &Shared, args: &LoadTask, error: AppError) -> AppError {
    explained(shared.get::<Localization>().format("MAP_Universe_Map_Load_Failed", &[&args.map]), error)
}

/// Ends a load, and starts the next one. Nothing is shown when the project was reloaded meanwhile.
fn finish(project: &mut Project, args: &LoadTask, loaded: Result<Loaded>) -> Result<()> {
    let loads = project.parts.get_mut::<MapLoads>().ok().and_then(|loads| loads.views.get_mut(&args.view));
    let loads = loads.ok_or_else(AppError::cancelled)?;
    let index = loads.running.iter().position(|load| load.ticket == args.ticket).ok_or_else(AppError::cancelled)?;
    loads.running.remove(index);

    let result = loaded.and_then(|loaded| show(project, args, loaded));
    if let Err(error) = &result {
        if error.code != ErrorCode::Cancelled {
            tracing::error!(details = error.details.as_deref().unwrap_or_default(), "{error}");
        }
    }
    go_on(project, args.view);
    emit(project, args.view, ViewChange::Active);
    result
}

fn show(project: &mut Project, args: &LoadTask, loaded: Loaded) -> Result<()> {
    let map = MapSession::open(project, loaded.info, args.view, loaded.file, loaded.offset);
    let map = map.map_err(|error| failed(&project.shared, args, error))?;
    *project.parts.get::<MapSession>()?.map(map)?.saved.lock() = loaded.saved;
    for publish in loaded.files {
        if let Err(error) = guarded(|| publish(project, map)) {
            tracing::error!("{}: {error}", args.map);
        }
    }
    if let Some(transform) = place_in_world(project, &args.map)? {
        move_map(project, &args.map, &transform)?;
    }
    let map = project.parts.get::<MapSession>()?.map(map)?;
    log_duplicate_ids(&project.shared, map);

    let root = map.root();
    let loads = project.parts.get_mut::<MapLoads>()?.views.entry(args.view).or_default();
    let Some(target) = loads.target.as_mut().filter(|target| target.map == args.map) else { return Ok(()) };
    target.is_loaded = true;
    let views = project.parts.get::<MapViews>()?;
    if views.pending.is_none() && views.get(args.view)?.objects().is_empty() {
        select(project, args.view, &[root], SelectMode::Replace)?;
    }
    Ok(())
}

/// Starts the next map in the queue when nothing is loading, and ends the batch after the last one.
fn go_on(project: &mut Project, view: u32) {
    loop {
        let loads = project.parts.get_mut::<MapLoads>().ok().and_then(|loads| loads.views.get_mut(&view));
        let Some(loads) = loads.filter(|loads| loads.running.is_empty()) else { return };
        let Some(next) = loads.queue.pop_front() else { break };
        // It can have been loaded some other way while it waited
        if project.parts.get::<MapSession>().is_ok_and(|session| session.find(&next).is_some()) {
            continue;
        }
        match check_params(project).and_then(|()| start(project, view, &next)) {
            Ok(()) => return,
            Err(error) => tracing::error!("{error}"),
        }
    }
    let loads = project.parts.get_mut::<MapLoads>().ok().and_then(|loads| loads.views.remove(&view));
    if let Some(target) = loads.and_then(|loads| loads.target).filter(|target| target.is_loaded) {
        pick_target(project, view, &target);
    }
    if project.parts.get::<MapLoads>().is_ok_and(|loads| !loads.is_busy()) {
        follow_link(project);
        // The link can have started another load
        if project.parts.get::<MapLoads>().is_ok_and(|loads| !loads.is_busy()) {
            place_waiting(project);
        }
    }
}

/// Shows the map that was asked for last, unless the user picked another one since (`ApplyPendingSelections`).
fn pick_target(project: &mut Project, view: u32, target: &Target) {
    let is_open = project.parts.get::<MapSession>().is_ok_and(|maps| maps.find(&target.map).is_some());
    if is_open && project.parts.get::<MapViews>().is_ok_and(|views| views.pending.is_none()) {
        // The view can't be closed while it loads
        let _ = MapViews::update(project, view, |view| {
            let picked = view.map();
            if picked.is_none() || picked == target.picked_before.as_deref() {
                view.show_map(Some(&target.map));
            }
        });
    }
}

/// Goes on without loads whose workers terminated unexpectedly.
pub(crate) fn remove_dead(project: &mut Project) -> Result<()> {
    let loads = project.parts.get::<MapLoads>()?;
    let dead = loads.dead(&project.shared);
    if dead.is_empty() {
        return Ok(());
    }
    let loads = project.parts.get_mut::<MapLoads>()?;
    let is_dead = |load: &Running| dead.contains(&load.ticket);
    let views = loads.views.iter_mut().filter(|(_, loads)| loads.running.iter().any(is_dead));
    let views: Vec<_> = views
        .map(|(view, loads)| {
            loads.running.retain(|load| !is_dead(load));
            *view
        })
        .collect();
    for view in views {
        go_on(project, view);
        emit(project, view, ViewChange::Active);
    }
    Ok(())
}

/// Regions with the same id: the games only know the first of them (`CheckDupeEntityIDs`).
pub(super) fn log_duplicate_ids(shared: &Shared, map: &OpenMap) {
    let mut names = BTreeMap::new();
    for id in map.objects() {
        let Some(object) = map.fields(*id).filter(|object| object.object_type().name.contains("Region")) else {
            continue;
        };
        // Only numbers that fit are used. The larger ones are negative in the C#, which leaves them out
        let Some(number) = entity_id(object).map(|id| id as i32).filter(|id| *id > 0) else { continue };
        let name = map.name_of(*id).into_owned();
        match names.get(&number) {
            Some(first) => {
                let words = shared.get::<Localization>();
                tracing::error!("{}", words.format("MAP_Universe_DuplicateCheck_Hit", &[&number, &name, first]));
            }
            None => drop(names.insert(number, name)),
        }
    }
}

/// A direct map writer cannot race an open of the same file. Claims live only for the duration of
/// the write and are released even when the task is cancelled or a disk operation fails.
#[derive(Default)]
struct DiskWriters(Arc<parking_lot::Mutex<HashSet<String>>>);
impl Part for DiskWriters {}

pub struct MapWriteClaim {
    held: Arc<parking_lot::Mutex<HashSet<String>>>,
    names: Vec<String>,
}

impl Drop for MapWriteClaim {
    fn drop(&mut self) {
        let mut held = self.held.lock();
        for name in &self.names {
            held.remove(name);
        }
    }
}

impl MapWriteClaim {
    pub fn acquire(project: &mut Project, names: &[String]) -> Result<Self> {
        let session = project.parts.get::<MapSession>()?;
        let pending = project.parts.get::<MapLoads>()?.pending(&project.shared);
        for name in names {
            if session.find(name).is_some() || pending.iter().any(|(other, ..)| other == name) {
                return Err(AppError::conflict(format!("{name} is open or being loaded")));
            }
        }
        let held = &project.parts.get_or_default::<DiskWriters>().0;
        let mut writing = held.lock();
        if let Some(name) = names.iter().find(|name| writing.contains(*name)) {
            return Err(AppError::conflict(format!("{name} is being written")));
        }
        writing.extend(names.iter().cloned());
        Ok(Self { held: held.clone(), names: names.to_vec() })
    }
}
