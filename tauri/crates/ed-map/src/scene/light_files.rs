//! The files that light maps, read once for all viewports of a project

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_containers::{unwrap_dcx, ReadOptions};
use sb_contract::{Part, Project, Result};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_render::scene_pipeline::{ColorLuts, LightingProfile};

use crate::dressing::gparams::StoredGparams;
use crate::lighting::lightmaps::AreaLightmaps;
use crate::lighting::volumes::BakedVolumes;

type Told = Box<dyn FnOnce() + Send>;

/// Files that are read once on another thread
pub(super) struct Files<T>(Mutex<HashMap<String, File<T>>>);

struct File<T> {
    /// How it was before stays until it has been read again
    there: Option<Arc<T>>,
    /// Those that wait for a read that has begun, and its number
    reading: Option<(u64, Vec<Told>)>,
    is_old: bool,
    reads: u64,
}

impl<T> Default for Files<T> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<T: Send + Sync + 'static> Files<T> {
    /// What is there now. `then` is called when there is something else.
    pub fn get(
        self: &Arc<Self>,
        name: &str,
        then: impl FnOnce() + Send + 'static,
        read: impl FnOnce() -> T + Send + 'static,
    ) -> Option<Arc<T>> {
        let mut files = self.0.lock();
        let file =
            files.entry(name.to_owned()).or_insert_with(|| File { there: None, reading: None, is_old: true, reads: 0 });
        if file.is_old {
            file.is_old = false;
            file.reads += 1;
            let (number, files, name) = (file.reads, self.clone(), name.to_owned());
            let waiting = file.reading.take().map(|(_, waiting)| waiting).unwrap_or_default();
            file.reading = Some((number, waiting));
            rayon::spawn(move || {
                let read = Arc::new(read());
                let told = {
                    let mut files = files.0.lock();
                    let Some(file) = files.get_mut(&name) else { return };
                    // Another read has begun since
                    if file.reading.as_ref().is_none_or(|(current, _)| *current != number) {
                        return;
                    }
                    file.there = Some(read);
                    file.reading.take().map(|(_, told)| told).unwrap_or_default()
                };
                told.into_iter().for_each(|then| then());
            });
        }
        if let Some((_, waiting)) = &mut file.reading {
            waiting.push(Box::new(then));
        }
        file.there.clone()
    }

    /// Reads it here if nobody has yet
    pub fn now(&self, name: &str, read: impl FnOnce() -> T) -> Arc<T> {
        let known = |files: &HashMap<String, File<T>>| files.get(name).filter(|file| !file.is_old)?.there.clone();
        if let Some(known) = known(&self.0.lock()) {
            return known;
        }
        let read = Arc::new(read());
        let mut files = self.0.lock();
        let file =
            files.entry(name.to_owned()).or_insert_with(|| File { there: None, reading: None, is_old: true, reads: 0 });
        // One that is being read replaces this
        file.is_old = false;
        file.there.insert(read).clone()
    }

    fn read_again(&self) {
        self.0.lock().values_mut().for_each(|file| file.is_old = true);
    }
}

/// The files with light that the viewports of a project share
#[derive(Default)]
pub(super) struct LightFiles {
    pub gparams: Arc<StoredGparams>,
    pub volumes: Arc<Files<BakedVolumes>>,
    /// By area. They are of the game and large, so they aren't read again.
    pub lightmaps: Arc<Files<AreaLightmaps>>,
    pub luts: Arc<Files<Option<Arc<ColorLuts>>>>,
}

impl LightFiles {
    /// When files were saved, which can be some of these
    pub fn forget_saved(&self) {
        self.gparams.clear();
        self.volumes.read_again();
        self.luts.read_again();
    }
}

pub(super) fn read_luts(project: &ProjectModel) -> Option<Arc<ColorLuts>> {
    let fs = project.files.fs();
    let read = |path: &str| -> sb_io::Result<Option<Vec<u8>>> {
        let Ok(path) = VfsPath::new(path) else { return Ok(None) };
        if !fs.exists(&path) {
            return Ok(None);
        }
        let bytes = fs.read(&path).map_err(|error| sb_io::Error::InvalidData(error.to_string()))?;
        Ok(Some(unwrap_dcx(&bytes, &ReadOptions::default())?.0.into_owned()))
    };
    let failed = |path: &str, error| tracing::error!("{path}: {error}");
    let files = LightingProfile::of(project.descriptor.project_type).luts;
    ColorLuts::load(files, read, failed).map(Arc::new)
}

/// Those of a project, for its viewports and for the tool that shows them
#[derive(Clone, Default)]
pub(super) struct SharedLight(pub Arc<LightFiles>);

impl Part for SharedLight {}

impl SharedLight {
    pub fn of(project: &Project) -> Result<Arc<LightFiles>> {
        Ok(project.parts.get::<Self>()?.0.clone())
    }
}
