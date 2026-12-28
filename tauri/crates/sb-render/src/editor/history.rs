//! The source byte counts and names loaded while Developer Tools is enabled.
//! Retain them across viewport changes, scoped to their project. These are
//! load totals, separate from current buffer occupancy or worker memory.
use super::{Host, Project, Resources, Scenes, Settings};
use crate::resources::Kind;
use parking_lot::Mutex;
use std::sync::Arc;

/// A page of loaded names together with the totals over all pages.
#[derive(Default)]
pub struct Consumption {
    pub bytes: u64,
    pub count: usize,
    pub names: Vec<String>,
}

impl Consumption {
    fn add(&mut self, name: &str, bytes: usize) {
        self.names.push(name.to_owned());
        self.count = self.names.len();
        self.bytes = self.bytes.saturating_add(bytes as u64);
    }

    fn page(&self, offset: usize, limit: usize) -> Self {
        let names = self.names.iter().skip(offset).take(limit).cloned().collect();
        Self { bytes: self.bytes, count: self.count, names }
    }
}

#[derive(Default)]
pub struct Usage {
    pub meshes: Consumption,
    pub textures: Consumption,
}

#[derive(Default)]
pub(super) struct History(Arc<Mutex<Usage>>);

impl History {
    pub fn attach(&self, host: &Host, resources: &Resources) {
        let settings = host.shared.clone();
        let history = self.0.clone();
        resources.observe_consumption(move |kind, name, bytes| {
            if settings.get::<Settings>().developer.Developer_Enable_Tools {
                let mut usage = history.lock();
                match kind {
                    Kind::Texture => usage.textures.add(name, bytes),
                    Kind::Model => usage.meshes.add(name, bytes),
                    _ => {}
                }
            }
        });
    }
}

pub fn usage(project: &Project, meshes: usize, textures: usize, limit: usize) -> Usage {
    let Ok(scenes) = project.parts.get::<Scenes>() else { return Usage::default() };
    let held = scenes.history.0.lock();
    Usage { meshes: held.meshes.page(meshes, limit), textures: held.textures.page(textures, limit) }
}

pub fn clear_usage(project: &Project) {
    if let Ok(scenes) = project.parts.get::<Scenes>() {
        let _old = std::mem::take(&mut *scenes.history.0.lock());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repeat_load_counts_twice_and_an_empty_page_preserves_totals() {
        let mut meshes = Consumption::default();
        for (name, bytes) in [("one", 4), ("two", 6), ("two", 6)] {
            meshes.add(name, bytes);
        }
        let page = meshes.page(1, 2);
        assert_eq!(page.names, ["two", "two"]);
        assert_eq!(page.bytes, 16);
        let empty = meshes.page(5, 1);
        assert!(empty.names.is_empty());
        assert_eq!(empty.count, 3);
        assert_eq!(empty.bytes, 16);
    }
}
