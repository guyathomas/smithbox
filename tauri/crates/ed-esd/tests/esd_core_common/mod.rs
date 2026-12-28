//! A project in a folder of its own, which goes away with it.
#![allow(dead_code, reason = "each test program uses other parts")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

use ed_esd::esd_core::bank::EsdBank;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::event::Event;
use sb_contract::*;
use sb_io::SoulsFile;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_scripts::Esd;
use sb_settings::Settings;

pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
    /// The documents of each `doc-changed`.
    pub changed: Receiver<Vec<DocId>>,
}

struct Events(Mutex<Sender<Vec<DocId>>>);

impl EventSink for Events {
    fn send(&self, event: &Event) {
        if let Event::DocChanged(changed) = event {
            let _ = self.0.lock().unwrap().send(changed.docs.clone());
        }
    }
}

impl World {
    /// `files`: those of `game/...` and `project/...`.
    pub fn new<'a>(game: ProjectType, files: impl IntoIterator<Item = (&'a str, Vec<u8>)>) -> Self {
        let folder = new_folder();
        fs::create_dir_all(folder.join("game")).unwrap();
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        let game_folder = folder.join("game");
        Self::make(game, folder, &game_folder)
    }

    /// An empty project of an installed game.
    pub fn of_game(game: ProjectType, folder: PathBuf, game_folder: &Path) -> Self {
        Self::make(game, folder, game_folder)
    }

    fn make(game: ProjectType, folder: PathBuf, game_folder: &Path) -> Self {
        fs::create_dir_all(folder.join("project")).unwrap();
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        ed_param::register(&mut registry);
        ed_project::register(&mut registry);
        ed_esd::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        host.shared.update::<Settings, _>(|all| {
            all.project.Project_Enable_Backup_Saves = false;
            all.project.Project_Enable_Comprehensive_Backups = false;
        });
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: game_folder.display().to_string(),
            enable_esd_editor: true,
            enable_param_editor: true,
            ..Descriptor::default()
        };
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        let (sender, changed) = channel();
        host.subscribe(Arc::new(Events(Mutex::new(sender))));
        Self { host, id, folder, changed }
    }

    pub fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    pub fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
        self.host.edit_project(self.id, edit)
    }

    pub fn read<R>(&self, read: impl FnOnce(&Project, &EsdBank) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<EsdBank>()?))).unwrap()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn new_folder() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    std::env::temp_dir().join(format!("esd-core-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed)))
}

/// A binder of ESDs with these names, as those of maps are.
pub fn binder_of(files: impl IntoIterator<Item = (String, Esd)>) -> Vec<u8> {
    let mut binder = Bnd4::default();
    for ((name, esd), id) in files.into_iter().zip(1..) {
        let name = Some(format!(r"N:\GR\data\INTERROOT_win64\script\talk\{name}.esd"));
        binder.files.push(BinderFile { id, name, bytes: esd.to_bytes().unwrap(), ..BinderFile::default() });
    }
    binder.to_bytes().unwrap()
}
