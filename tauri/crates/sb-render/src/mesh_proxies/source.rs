use std::any::Any;
use std::sync::{Arc, OnceLock};

use super::MeshPart;
use crate::flver_model::ModelResource;
use crate::resources::{AccessLevel, Change, Handle, Resource};

/// A resource that can be drawn
pub trait HasMeshes: Resource {
    /// The same ones each time, so that objects can share what is made of them
    fn parts(&self) -> &[Arc<MeshPart>];
}

impl HasMeshes for ModelResource {
    fn parts(&self) -> &[Arc<MeshPart>] {
        self.parts.get_or_init(|| MeshPart::of_model(self))
    }
}

/// For the field of a resource that keeps its parts
pub(crate) type Parts = OnceLock<Vec<Arc<MeshPart>>>;

/// Gets the parts that are there now
pub(super) type Arrived = Box<dyn Fn(&[Arc<MeshPart>]) + Send>;
/// What keeps a source going while it is there
pub(super) type Held = Box<dyn Any + Send + Sync>;

/// What an object is made of
pub struct MeshSource(Kind);

enum Kind {
    Parts(Vec<Arc<MeshPart>>),
    Resource(Box<dyn FnOnce(Arrived) -> Held + Send>),
}

impl MeshSource {
    /// A model, collision or navmesh of a pool. It is used from now on, and doesn't have to be there yet.
    pub fn resource<T: HasMeshes>(handle: &Handle<T>) -> Self {
        let handle = handle.clone();
        Self(Kind::Resource(Box::new(move |arrived| {
            let used = handle.acquire();
            // Not to wait for the listener
            if let Some(resource) = handle.get() {
                arrived(resource.parts());
            }
            let listener = handle.listen(AccessLevel::Drawing, move |change| match change {
                Change::Loaded(resource) => arrived(resource.parts()),
                Change::Unloaded => arrived(&[]),
            });
            Box::new((listener, used))
        })))
    }

    /// Meshes that are there already
    pub fn parts(parts: impl IntoIterator<Item = Arc<MeshPart>>) -> Self {
        Self(Kind::Parts(parts.into_iter().collect()))
    }

    pub(super) fn connect(self, arrived: Arrived) -> Option<Held> {
        match self.0 {
            Kind::Parts(parts) => {
                arrived(&parts);
                None
            }
            Kind::Resource(connect) => Some(connect(arrived)),
        }
    }
}
