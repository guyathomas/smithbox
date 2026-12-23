//! The project list and which projects are open. A shared value, so everyone can read it without a lock.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use parking_lot::{Mutex, MutexGuard};
use sb_contract::event::{LoadState, OpenProjectInfo, ProjectsChanged};
use sb_contract::{App, AppError, Descriptor, Event, Host, Project, ProjectId, Result, Shared};
use sb_project::project_model::{Descriptors, ProjectModel};
use sb_settings::Localization;

use super::text;

/// Change it with [`change`], so that events keep the order of the changes. Only descriptors may change without:
/// [`edit_descriptor`].
#[derive(Clone, Default)]
pub struct Projects {
    /// In the order of their files, new ones at the end.
    pub list: Vec<Arc<Descriptor>>,
    /// In the order they were opened.
    pub open: Vec<OpenProjectInfo>,
    pub selected: Option<ProjectId>,
    /// The guid of the one that is being opened.
    pub loading: Option<String>,
}

impl Projects {
    pub fn descriptor(&self, guid: &str) -> Result<&Arc<Descriptor>> {
        let found = self.list.iter().find(|descriptor| descriptor.project_guid == guid);
        found.ok_or_else(|| AppError::not_found("The project isn't in the list").with_details(guid))
    }

    pub fn open_project(&self, id: ProjectId) -> Result<&OpenProjectInfo> {
        self.open.iter().find(|open| open.id == id).ok_or_else(|| AppError::not_found("The project is closed"))
    }

    pub fn id_of(&self, guid: &str) -> Option<ProjectId> {
        self.open.iter().find(|open| open.guid == guid).map(|open| open.id)
    }

    /// Changes the copy that counts. Gives whether there is such a project.
    pub(super) fn edit(&mut self, guid: &str, change: impl FnOnce(&mut Descriptor)) -> bool {
        let found = self.list.iter_mut().find(|descriptor| descriptor.project_guid == guid);
        found.map(|descriptor| change(Arc::make_mut(descriptor))).is_some()
    }

    /// `SetAsAutoLoad`: this one is opened when the program starts, and no other.
    pub(super) fn set_auto_load(&mut self, guid: &str) {
        for descriptor in &mut self.list {
            let is_it = descriptor.project_guid == guid;
            if descriptor.auto_select != is_it {
                Arc::make_mut(descriptor).auto_select = is_it;
            }
        }
    }

    /// Another open project takes the place of one that was closed, rather than none (`UnloadProject`).
    pub(super) fn select_next(&mut self) {
        let next = self.open.iter().find(|open| open.state == LoadState::Loaded);
        self.selected = next.map(|open| open.id);
        if let Some(guid) = next.map(|open| open.guid.clone()) {
            self.set_auto_load(&guid);
        }
    }

    fn event(&self) -> Event {
        Event::ProjectsChanged(ProjectsChanged { open: self.open.clone(), selected: self.selected })
    }
}

/// Changes the list and tells the page. The app is locked meanwhile, or two events could arrive in the wrong order.
pub(super) fn change<R>(host: &Host, change: impl FnOnce(&mut Projects) -> Result<R>) -> Result<R> {
    host.edit_app(|app| change_in(app, change))
}

/// [`change`] for a command that has the app already.
pub(super) fn change_in<R>(app: &mut App, change: impl FnOnce(&mut Projects) -> Result<R>) -> Result<R> {
    let result = app.shared.update(change)?;
    app.emit(app.shared.get::<Projects>().event());
    Ok(result)
}

/// The descriptor of an open project as it is now. The one in [`ProjectModel`] is as it was when the project was opened.
pub fn descriptor(project: &Project) -> Result<Arc<Descriptor>> {
    let opened = &project.parts.get::<ProjectModel>()?.descriptor;
    let projects = project.shared.get::<Projects>();
    Ok(projects.descriptor(&opened.project_guid).cloned().unwrap_or_else(|_| Arc::new(opened.clone())))
}

/// Changes the descriptor of an open project, such as its pinned rows. Its file follows within a second, so this may be
/// called in an edit. The configuration (name, folders, editors) is changed by `project/save-descriptor`.
pub fn edit_descriptor(project: &Project, change: impl FnOnce(&mut Descriptor)) -> Result<()> {
    let guid = &project.parts.get::<ProjectModel>()?.descriptor.project_guid;
    match project.shared.update(|projects: &mut Projects| projects.edit(guid, change)) {
        true => Ok(()),
        false => Err(AppError::not_found("The project isn't in the list any more")),
    }
}

/// The files of the project list. Locked while they are read and written, so only for tasks and threads without a lock.
#[derive(Clone, Default)]
pub(super) struct Store(Arc<Mutex<Option<Files>>>);

pub(super) struct Files {
    pub descriptors: Descriptors,
    /// What was last written or read, to see quickly that nothing changed.
    saved: HashMap<String, Arc<Descriptor>>,
    /// Those the user knows can't be written.
    warned: HashSet<String>,
}

impl Files {
    /// The file is as this is.
    pub fn saved(&mut self, descriptor: &Arc<Descriptor>) {
        self.saved.insert(descriptor.project_guid.clone(), descriptor.clone());
    }
}

impl Store {
    pub fn lock(&self) -> MutexGuard<'_, Option<Files>> {
        self.0.lock()
    }
}

/// Reads the project list.
pub(super) fn load(host: &Host, descriptors: Descriptors) -> Result<()> {
    let shared = &host.shared;
    let store = shared.get::<Store>();
    let mut files = store.lock();
    let (list, warnings) = descriptors.load(&text(shared));
    warnings.iter().for_each(super::log_warning);
    let list: Vec<_> = list.into_iter().map(Arc::new).collect();
    let saved = list.iter().map(|descriptor| (descriptor.project_guid.clone(), descriptor.clone())).collect();
    *files = Some(Files { descriptors, saved, warned: HashSet::new() });
    change(host, |projects| {
        projects.list = list;
        Ok(())
    })
}

/// Writes the descriptors that changed. Failures are logged once; they are tried again the next time. Gives the guids of
/// those that couldn't be written.
pub(super) fn save(shared: &Shared) -> HashMap<String, AppError> {
    let store = shared.get::<Store>();
    let mut files = store.lock();
    let Some(files) = &mut *files else { return HashMap::new() };
    // Taken after the lock: an older state must not be written after a newer one
    let projects = shared.get::<Projects>();
    let mut failed = HashMap::new();
    for descriptor in &projects.list {
        let guid = &descriptor.project_guid;
        if files.saved.get(guid).is_some_and(|saved| Arc::ptr_eq(saved, descriptor) || saved == descriptor) {
            continue;
        }
        match files.descriptors.save(descriptor) {
            Ok(()) => {
                files.saved.insert(guid.clone(), descriptor.clone());
                files.warned.remove(guid);
            }
            Err(error) => {
                if files.warned.insert(guid.clone()) {
                    let message = shared.get::<Localization>().format("EDITOR_Data_Failed_Write_File", &[guid]);
                    tracing::error!("{message}\n{error}");
                }
                failed.insert(guid.clone(), error);
            }
        }
    }
    failed
}
