//! Opening, closing and changing projects (`ProjectOrchestrator.cs`, `ProjectEntry.cs`).

use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use parking_lot::{Mutex, MutexGuard};
use sb_containers::oodle;
use sb_contract::event::{LoadState, OpenProjectInfo};
use sb_contract::services::ProjectExtension;
use sb_contract::*;
use sb_edit::{wait_for_saves, Edit};
use sb_project::project_model::{apply_configuration, validate, Draft, ProjectModel};
use sb_settings::{Localization, Settings};

use super::crash::guarded;
use super::load_trace::Trace;
use super::state::{self, change, Projects, Store};
use super::{files, log_warning, text, EditorInfo, EditorState, ListedProject, ProjectConfiguration, ProjectList};

/// The editors of an open project.
pub(super) struct Editors {
    pub all: Vec<EditorInfo>,
    /// The one that was shown last, with its view.
    pub shown: Option<(&'static str, Option<u32>)>,
}
impl Part for Editors {}

pub(super) fn list(shared: &Shared) -> ProjectList {
    let projects = shared.get::<Projects>();
    let list = projects.list.iter().map(|descriptor| {
        let open = projects.open.iter().find(|open| open.guid == descriptor.project_guid);
        ListedProject {
            configuration: configuration(descriptor),
            game: descriptor.project_type,
            game_folder: descriptor.project_type.folder(),
            auto_load: descriptor.auto_select,
            open: open.map(|open| open.id),
            state: open.map(|open| open.state),
        }
    });
    ProjectList {
        projects: list.collect(),
        open: projects.open.clone(),
        selected: projects.selected,
        loading: projects.loading.clone(),
    }
}

fn configuration(descriptor: &Descriptor) -> ProjectConfiguration {
    let editors = editor::EDITOR_IDS.into_iter().filter(|id| descriptor.is_enabled(id));
    ProjectConfiguration {
        guid: descriptor.project_guid.clone(),
        name: descriptor.project_name.clone(),
        project_path: descriptor.project_path.clone(),
        data_path: descriptor.data_path.clone(),
        folder_tag: descriptor.folder_tag.clone(),
        enable_external_material_data: descriptor.enable_external_material_data,
        editors: editors.map(str::to_owned).collect(),
    }
}

/// One project is opened or reloaded at a time.
#[derive(Clone, Default)]
struct Turn(Arc<Mutex<()>>);

impl Turn {
    fn take(&self, cx: &TaskContext) -> Result<MutexGuard<'_, ()>> {
        loop {
            cx.check()?;
            if let Some(turn) = self.0.try_lock_for(Duration::from_millis(100)) {
                return Ok(turn);
            }
        }
    }
}

/// Opens the project that is marked for it (`LoadExistingProjects`).
pub(super) fn auto_load(host: &Arc<Host>) {
    let projects = host.shared.get::<Projects>();
    let Some(marked) = projects.list.iter().find(|descriptor| descriptor.auto_select) else { return };
    let args = serde_json::json!({ "guid": marked.project_guid, "atStart": true });
    if let Err(error) = host.call(Call { name: "project/open".to_owned(), project: None, args }) {
        tracing::error!("{error}");
    }
}

/// Opens a project and selects it. One that is open already is only selected.
pub(super) fn open(cx: &TaskContext, guid: &str, at_start: bool) -> Result<ProjectId> {
    let turns = cx.shared().get::<Turn>();
    let _turn = turns.take(cx)?;
    let projects = cx.shared().get::<Projects>();
    if let Some(id) = projects.id_of(guid) {
        if cx.host().is_open(id) {
            cx.host().edit_app(|app| select(app, id))?;
            return Ok(id);
        }
        // It was closed at this moment, and is still on the list
        forget(cx.host(), id, true)?;
    }
    let descriptor = projects.descriptor(guid)?.clone();
    let assign = cx.shared().get::<Settings>().project.Project_Enable_Automatic_Auto_Load_Assignment;
    load_and_select(cx, &descriptor, assign, at_start)
}

/// While this lives, the page is told that the project is being opened.
struct Loading<'a>(&'a Host);

impl<'a> Loading<'a> {
    fn new(host: &'a Host, guid: &str) -> Result<Self> {
        change(host, |projects| {
            projects.loading = Some(guid.to_owned());
            Ok(Self(host))
        })
    }
}

impl Drop for Loading<'_> {
    fn drop(&mut self) {
        let _ = change(self.0, |projects| {
            projects.loading = None;
            Ok(())
        });
    }
}

fn load_and_select(cx: &TaskContext, descriptor: &Descriptor, assign: bool, at_start: bool) -> Result<ProjectId> {
    let loading = Loading::new(cx.host(), &descriptor.project_guid)?;
    let trace = Trace::begin(cx.shared(), &descriptor.project_name);
    let result = trace.run("project", || load(cx, descriptor, assign, &trace));
    drop(trace);
    drop(loading);
    if let Err(error) = result.as_ref().filter_cancelled() {
        let localization = cx.shared().get::<Localization>();
        let message = localization.format("PROJECT_Load_Failed_Message", &[&descriptor.project_name, &error.message]);
        let details = error.details.clone().unwrap_or_default();
        // Nobody waits for the answer when the program starts, so the user gets a message box
        match at_start {
            true => tracing::error!(priority = "high", details, "{message}"),
            false => tracing::error!(details, "{message}"),
        }
    }
    result
}

trait FilterCancelled<'a> {
    /// `Ok` for a cancelled task, which is no failure.
    fn filter_cancelled(self) -> std::result::Result<(), &'a AppError>;
}

impl<'a, T> FilterCancelled<'a> for std::result::Result<T, &'a AppError> {
    fn filter_cancelled(self) -> std::result::Result<(), &'a AppError> {
        match self {
            Err(error) if error.code != ErrorCode::Cancelled => Err(error),
            _ => Ok(()),
        }
    }
}

fn progress(cx: &TaskContext, fraction: f32) -> Result<()> {
    cx.progress((fraction * 1000.0) as usize, 1000)
}

/// Where the editors begin. `Step::fraction` has what comes before.
const EDITORS_FROM: f32 = 0.4;

/// What crates without an editor put into each project. One that fails is missing there, and the project opens.
fn extend(host: &Arc<Host>, project: &mut Project) {
    for extension in host.shared.services::<dyn ProjectExtension>() {
        let (reason, details) = match guarded(|| extension.opened(host, project)) {
            Some(Ok(())) => continue,
            Some(Err(error)) => (error.message, error.details.unwrap_or_default()),
            // The hook for panics has written down which
            None => ("It crashed".to_owned(), String::new()),
        };
        tracing::warn!(details, "A part of Smithbox is missing in this project: {reason}");
    }
}

fn load(cx: &TaskContext, descriptor: &Descriptor, assign: bool, trace: &Trace) -> Result<ProjectId> {
    let (host, shared) = (cx.host(), cx.shared());
    let settings = shared.get::<Settings>();
    let text = text(shared);
    cx.title(format!("{}: {}", text("PROJECT_Setup_Progress_Phase_Init_Project", &[]), descriptor.project_name));
    tracing::info!("Opening \"{}\" ({})", descriptor.project_name, descriptor.project_type);

    prepare_oodle(Path::new(&descriptor.data_path), shared);
    let (model, warnings) = ProjectModel::open(descriptor, &settings, &text, |step| {
        // In the file at once, to see how far it got if the program is killed
        tracing::debug!("{step:?}");
        trace.note(&format!("{step:?}"));
        cx.message(text(step.key(), &[]));
        progress(cx, step.fraction())
    })?;
    warnings.iter().for_each(log_warning);

    let editors = shared.editors().iter().map(|editor| {
        let availability = editor.available(descriptor);
        let state = (availability == Availability::Available).then_some(EditorState::Loading);
        EditorInfo { id: editor.id(), availability, state }
    });
    let editors = Editors { all: editors.collect(), shown: None };
    let id = host.add_project(|project| {
        project.parts.insert(model.files.clone());
        project.parts.insert(model);
        project.parts.insert(editors);
        extend(host, project);
        Ok(())
    })?;
    let opened = OpenProjectInfo {
        id,
        guid: descriptor.project_guid.clone(),
        name: descriptor.project_name.clone(),
        state: LoadState::Loading,
    };
    let finish = || {
        change(host, |projects| {
            projects.open.push(opened);
            Ok(())
        })?;
        load_editors(cx, id, trace)?;
        trace.note("finalizing");
        cx.message(text("PROJECT_Setup_Progress_Step_Finalizing", &[]));
        progress(cx, 1.0)?;
        change(host, |projects| {
            // Closed in the meantime when it isn't there
            let open = projects.open.iter_mut().find(|open| open.id == id && host.is_open(id));
            let open = open.ok_or_else(AppError::cancelled)?;
            open.state = LoadState::Loaded;
            projects.selected = Some(id);
            if assign {
                projects.set_auto_load(&descriptor.project_guid);
            }
            Ok(())
        })
    };
    if let Err(error) = finish() {
        // `NotFound` when the user closed it, which was the reason to stop
        let _ = host.close_project(id, |project| {
            unload_editors(project);
            Ok(())
        });
        forget(host, id, true)?;
        return Err(error);
    }
    tracing::info!("Opened \"{}\"", descriptor.project_name);
    Ok(id)
}

/// Loads the data of the editors beside each other. One that fails is unavailable, the others go on.
fn load_editors(cx: &TaskContext, id: ProjectId, trace: &Trace) -> Result<()> {
    let (host, shared) = (cx.host(), cx.shared());
    cx.message(text(shared)("PROJECT_Setup_Progress_Step_Load_Project_Editors", &[]));
    let waiting = host.read_project(id, |project| {
        let editors = &project.parts.get::<Editors>()?.all;
        Ok(editors.iter().filter(|editor| editor.state.is_some()).map(|editor| editor.id).collect::<Vec<_>>())
    })?;
    if let [only] = waiting[..] {
        // It can show its own steps
        load_editor(&cx.for_project(id).part(EDITORS_FROM, 1.0), id, only, trace);
        return cx.for_project(id).check();
    }

    let (send, receive) = mpsc::channel();
    thread::scope(|scope| {
        for editor in &waiting {
            // Their progress would jump back and forth, so only finished ones count
            let (send, cx) = (send.clone(), TaskContext::detached(host, Some(id)));
            scope.spawn(move || {
                load_editor(&cx, id, editor, trace);
                let _ = send.send(());
            });
        }
        let mut done = 0;
        while done < waiting.len() {
            match receive.recv_timeout(Duration::from_millis(100)) {
                Ok(()) => done += 1,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            let part = done as f32 / waiting.len() as f32;
            if let Err(error) = progress(cx, EDITORS_FROM + (1.0 - EDITORS_FROM) * part) {
                // Which stops the others at their next step
                let _ = host.close_project(id, |project| {
                    unload_editors(project);
                    Ok(())
                });
                return Err(error);
            }
        }
        cx.for_project(id).check()
    })
}

fn load_editor(cx: &TaskContext, id: ProjectId, editor_id: &'static str, trace: &Trace) {
    let Some(editor) = cx.shared().editor(editor_id) else { return };
    tracing::debug!("Loading the data of {editor_id}");
    let result = trace.run(editor_id, || {
        guarded(|| editor.load(cx)).unwrap_or_else(|| Err(AppError::internal("Something went wrong inside Smithbox")))
    });
    let state = match result {
        Ok(()) => EditorState::Loaded,
        Err(error) => {
            if error.code != ErrorCode::Cancelled {
                let message = text(cx.shared())("PROJECT_Setup_Failed_Init_Failed_Project_Data_Setup", &[]);
                let details = error.details.clone().unwrap_or_default();
                tracing::error!(details, "{message} ({editor_id})\n{error}");
            }
            EditorState::Failed { error }
        }
    };
    let failed = state != EditorState::Loaded;
    let set = cx.host().edit_project(id, |project| {
        if failed {
            // What it had put in before it failed
            guarded(|| editor.unload(project));
        }
        let editors = project.parts.get_mut::<Editors>()?;
        for info in editors.all.iter_mut().filter(|info| info.id == editor_id) {
            info.state = Some(state.clone());
        }
        Ok(())
    });
    if set.is_ok() {
        // Tells the page to ask for the editors again
        let _ = change(cx.host(), |_| Ok(()));
    }
}

fn unload_editors(project: &mut Project) {
    let shared = project.shared.clone();
    for editor in shared.editors().iter().rev() {
        guarded(|| editor.unload(project));
    }
}

/// Oodle isn't distributed with Smithbox: it is loaded from the folder of a game that has it. C# copies every version it
/// finds beside the program and takes the lowest of them, so a folder stays until one with a lower version comes.
pub fn prepare_oodle(game: &Path, shared: &Shared) {
    static FOUND: Mutex<Option<u32>> = Mutex::new(None);
    const VERSIONS: [u32; 3] = [6, 8, 9];

    let has = |folder: &Path, version: u32| folder.join(oodle::library_file_name(version)).is_file();
    let mut found = FOUND.lock();
    match VERSIONS.into_iter().find(|version| has(game, *version)) {
        Some(version) => {
            if found.is_none_or(|current| version < current) {
                *found = Some(version);
                oodle::set_folder(Some(game.to_owned()));
            }
        }
        None if !cfg!(windows) && !oodle::is_available() => {
            // The games are for Windows, so elsewhere their folder has a library that can't be used
            if VERSIONS.into_iter().any(|version| game.join(format!("oo2core_{version}_win64.dll")).is_file()) {
                let system = if cfg!(target_os = "macos") { "macOS" } else { "Linux" };
                let folder = game.display().to_string();
                let localization = shared.get::<Localization>();
                tracing::warn!("{}", localization.format("PLATFORM_Oodle_Missing", &[&system, &folder]));
            }
        }
        None => {}
    }
}

/// Makes an open project the one whose editors are shown. It is then also opened at the next start (`SelectProject`).
pub(super) fn select(app: &mut App, id: ProjectId) -> Result<()> {
    state::change_in(app, |projects| {
        let open = projects.open_project(id)?;
        if open.state != LoadState::Loaded {
            return Err(AppError::refused("The project is still being loaded"));
        }
        let guid = open.guid.clone();
        projects.selected = Some(id);
        projects.set_auto_load(&guid);
        Ok(())
    })
}

/// Takes a closed project off the list of open ones. `hand_over`: another one is selected in its place.
fn forget(host: &Host, id: ProjectId, hand_over: bool) -> Result<()> {
    change(host, |projects| {
        projects.open.retain(|open| open.id != id);
        if projects.selected == Some(id) {
            projects.selected = None;
            if hand_over {
                projects.select_next();
            }
        }
        Ok(())
    })
}

/// Closes a project after its running saves. `Refused` when something is unsaved, unless `discard`.
pub(super) fn close(cx: &TaskContext, id: ProjectId, discard: bool) -> Result<()> {
    close_and(cx, id, discard, true)
}

fn close_and(cx: &TaskContext, id: ProjectId, discard: bool, hand_over: bool) -> Result<()> {
    let host = cx.host();
    let shared = cx.shared();
    let name = shared.get::<Projects>().open_project(id)?.name.clone();
    loop {
        cx.check()?;
        // Fails when the project was closed by someone else, which `close_project` reports
        let _ = wait_for_saves(&cx.for_project(id));
        let mut is_saving = false;
        let closed = host.close_project(id, |project| {
            is_saving = project.is_saving();
            if is_saving {
                return Err(AppError::refused("A save is running"));
            }
            let unsaved = files::unsaved(project);
            if !discard && !unsaved.is_empty() {
                let files: Vec<_> = unsaved.into_iter().map(|file| file.name).collect();
                let localization = shared.get::<Localization>();
                let message = localization.format("APP_Project_Has_Unsaved_Files", &[&name, &files.join(", ")]);
                return Err(AppError::refused(message));
            }
            unload_editors(project);
            Ok(())
        });
        if is_saving {
            // Another one began between the two steps
            continue;
        }
        closed?;
        break;
    }
    tracing::info!("Closed \"{name}\"");
    forget(host, id, hand_over)
}

/// Closes a project and opens it again, with its descriptor as it is now. Gives the new id.
pub(super) fn reload(cx: &TaskContext, id: ProjectId, discard: bool) -> Result<ProjectId> {
    let turns = cx.shared().get::<Turn>();
    let _turn = turns.take(cx)?;
    let projects = cx.shared().get::<Projects>();
    let descriptor = projects.descriptor(&projects.open_project(id)?.guid)?.clone();
    // Before the open project is closed: one that can't be opened stays as it is
    ProjectModel::check(&descriptor, &text(cx.shared()))?;
    close_and(cx, id, discard, false)?;
    load_and_select(cx, &descriptor, false, false).inspect_err(|_| {
        let _ = change(cx.host(), |projects| {
            if projects.selected.is_none() {
                projects.select_next();
            }
            Ok(())
        });
    })
}

/// Changes a project as the user edited it (`UpdateProject`). An open project has to be reloaded to follow.
pub(super) fn save_configuration(cx: &TaskContext, new: &ProjectConfiguration) -> Result<()> {
    let shared = cx.shared();
    let mut others = Vec::new();
    let mut edited = None;
    for descriptor in &shared.get::<Projects>().list {
        others.push(Descriptor::clone(descriptor));
        if descriptor.project_guid == new.guid {
            edited = Some(Descriptor::clone(descriptor));
        }
    }
    let mut edited = edited.ok_or_else(|| AppError::not_found("The project isn't in the list"))?;
    edited.project_name.clone_from(&new.name);
    edited.project_path.clone_from(&new.project_path);
    edited.data_path.clone_from(&new.data_path);
    edited.folder_tag.clone_from(&new.folder_tag);
    edited.enable_external_material_data = new.enable_external_material_data;
    for id in editor::EDITOR_IDS {
        if let Some(switch) = edited.switch(id) {
            *switch = new.editors.iter().any(|editor| editor == id);
        }
    }
    if let Some(unknown) = new.editors.iter().find(|id| !edited.is_enabled(id)) {
        return Err(AppError::invalid(format!("There is no editor \"{unknown}\"")));
    }
    let problems = validate(&Draft { descriptor: &edited, is_new: false, others: &others });
    if let Some(problem) = problems.into_iter().find(|problem| !problem.is_warning) {
        let arguments: Vec<_> = problem.arguments.iter().map(String::as_str).collect();
        return Err(AppError::invalid(text(shared)(problem.key, &arguments)));
    }

    change(cx.host(), |projects| {
        projects.edit(&new.guid, |descriptor| apply_configuration(descriptor, &edited));
        let name = projects.descriptor(&new.guid)?.project_name.clone();
        projects.open.iter_mut().filter(|open| open.guid == new.guid).for_each(|open| open.name.clone_from(&name));
        Ok(())
    })?;
    state::save(shared).remove(&new.guid).map_or(Ok(()), Err)
}

/// Adds a project to the list, for `ed-project`. `template` is made by `project_model::new_descriptor` or `import_legacy`.
/// The page opens it afterwards with `project/open`.
pub fn create(cx: &TaskContext, template: &Descriptor) -> Result<Arc<Descriptor>> {
    let shared = cx.shared();
    let store = shared.get::<Store>();
    let mut files = store.lock();
    let files = files.as_mut().ok_or_else(|| AppError::not_loaded("The project list isn't loaded"))?;
    let (descriptor, warnings) = files.descriptors.create(template, &shared.get::<Settings>(), &text(shared))?;
    warnings.iter().for_each(log_warning);
    let descriptor = Arc::new(descriptor);
    files.saved(&descriptor);
    change(cx.host(), |projects| {
        projects.list.push(descriptor.clone());
        Ok(())
    })?;
    Ok(descriptor)
}

/// Takes a project out of the list and closes it. Its folder isn't touched (`RemoveProject`).
pub(super) fn remove(cx: &TaskContext, guid: &str, discard: bool) -> Result<()> {
    let shared = cx.shared();
    let turns = shared.get::<Turn>();
    let _turn = turns.take(cx)?;
    shared.get::<Projects>().descriptor(guid)?;
    if let Some(id) = shared.get::<Projects>().id_of(guid) {
        close(cx, id, discard)?;
    }
    let store = shared.get::<Store>();
    // Until the list is changed, or the housekeeping could write the file again
    let files = store.lock();
    let files = files.as_ref().ok_or_else(|| AppError::not_loaded("The project list isn't loaded"))?;
    files.descriptors.remove(guid)?;
    change(cx.host(), |projects| {
        projects.list.retain(|descriptor| descriptor.project_guid != guid);
        Ok(())
    })
}

/// A project that crashes the program while it is loaded would do so at every start.
pub(super) fn clear_auto_load_of_loading(shared: &Shared) {
    if let Some(guid) = shared.get::<Projects>().loading.clone() {
        shared.update(|projects: &mut Projects| projects.edit(&guid, |descriptor| descriptor.auto_select = false));
        state::save(shared);
    }
}

/// For the end of the program: no other project takes the place of the selected one, and the one to open at the next
/// start stays.
pub(super) fn close_all(cx: &TaskContext, discard: bool) -> Result<()> {
    for open in &cx.shared().get::<Projects>().open {
        match close_and(cx, open.id, discard, false) {
            Err(error) if error.code != ErrorCode::NotFound => {
                // The program stays open
                change(cx.host(), |projects| {
                    if projects.selected.is_none() {
                        projects.select_next();
                    }
                    Ok(())
                })?;
                return Err(error);
            }
            _ => {}
        }
    }
    Ok(())
}
