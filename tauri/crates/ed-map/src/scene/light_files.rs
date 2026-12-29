//! Project cache of the metadata and lookup tables used by the rendering controls.
//! GPU textures and their leases are owned by each scene's worker.

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::services::ProjectExtension;
use sb_contract::{Host, Part, Project, Result};
use sb_render::scene_pipeline::ColorGradingLuts;

use crate::lighting::files::StoredGparams;
use crate::lighting::volumes::BakedVolumes;

#[derive(Default)]
pub(super) struct Files<T>(Mutex<HashMap<String, Arc<T>>>);

impl<T> Files<T> {
    pub fn now(&self, name: &str, read: impl FnOnce() -> T) -> Arc<T> {
        if let Some(file) = self.0.lock().get(name) {
            return file.clone();
        }
        let loaded = Arc::new(read());
        self.0.lock().entry(name.to_owned()).or_insert(loaded).clone()
    }
}

#[derive(Default)]
pub(super) struct LightFiles {
    pub gparams: StoredGparams,
    pub volumes: Files<BakedVolumes>,
    pub luts: Files<Option<Arc<ColorGradingLuts>>>,
}

impl LightFiles {
    pub fn forget_saved(&self) {
        self.gparams.clear();
        self.volumes.0.lock().clear();
        self.luts.0.lock().clear();
    }
}

pub(super) struct Extension;

impl ProjectExtension for Extension {
    fn opened(&self, _host: &Arc<Host>, project: &mut Project) -> Result<()> {
        project.parts.get_or_default::<SharedLight>();
        Ok(())
    }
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
