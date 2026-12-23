use std::any::Any;
use std::error::Error;
use std::sync::{Arc, OnceLock};

use sb_project::locators::resource_name::{file_name, normalize};

use super::{AccessLevel, Container, Kind, Pool, Resource};

/// Any resource, as the pools hold it
pub(super) type AnyResource = Arc<dyn Any + Send + Sync>;
pub(super) type LoadResult = Result<AnyResource, Box<dyn Error + Send + Sync>>;
pub(super) type Loader = Arc<dyn Fn(&[u8], &LoadContext) -> LoadResult + Send + Sync>;

/// How the kinds of resources are made of their files. Textures are always there.
///
/// ```ignore
/// Loaders::default().with(move |data, context| ModelResource::load(&geometry, data, context))
/// ```
#[derive(Clone, Default)]
pub struct Loaders([Option<Loader>; Kind::COUNT]);

impl Loaders {
    /// `load` gets the file without the compression around it. It is called on several threads at once and may take as long as it
    /// needs. It must not wait for another load. An error is logged and leaves the resource out, and so does a panic.
    #[must_use]
    pub fn with<T: Resource, E: Into<Box<dyn Error + Send + Sync>>>(
        mut self,
        load: impl Fn(&[u8], &LoadContext) -> Result<T, E> + Send + Sync + 'static,
    ) -> Self {
        self.0[T::KIND as usize] = Some(Arc::new(move |data, context| match load(data, context) {
            Ok(resource) => Ok(Arc::new(resource)),
            Err(error) => Err(error.into()),
        }));
        self
    }

    pub(super) fn get(&self, kind: Kind) -> Option<&Loader> {
        self.0[kind as usize].as_ref()
    }
}

/// Where a resource came from
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// What it is found by, such as `c1234`
    pub name: String,
    /// The path in its binder, the name in its TPF, or the path of its own file. As it is there, such as
    /// `N:\GR\chr\c1234.flver`.
    pub entry: String,
    /// What was loaded, also when the resource was in a container inside that
    pub container: Container,
    /// Of two resources with one name in a pool the lower one stays: what comes from the container that was loaded first, and
    /// in that what comes first
    pub order: u64,
}

impl Source {
    pub(super) fn new(entry: &str, container: &Container, order: u64) -> Self {
        Self { name: normalize(entry), entry: entry.to_owned(), container: container.clone(), order }
    }

    /// The file name as it is in the container, such as `h0000B0A10.hkx.dcx`
    pub fn file_name(&self) -> &str {
        file_name(&self.entry)
    }

    /// The place of the container among those of its pool
    pub(super) fn sequence(&self) -> u32 {
        (self.order >> 32) as u32
    }
}

/// What a loader can know besides the bytes
pub struct LoadContext {
    /// The pool it is loaded into, where it asks for what it needs, such as the textures of a model. They may come later:
    /// [`Pool::find`] and [`Handle::listen`](super::Handle::listen).
    pub pool: Pool,
    pub source: Source,
    pub access: AccessLevel,
    /// See [`LoadOptions::connect_collision`](super::LoadOptions::connect_collision)
    pub connect_collision: bool,
    /// The Havok types that the collision of a map leaves out of its files, if its binder has them
    pub compendium: Option<Arc<Compendium>>,
}

/// The `.compendium` of a binder, which is read once for all its collision
pub struct Compendium {
    bytes: Vec<u8>,
    parsed: OnceLock<AnyResource>,
}

impl Compendium {
    pub(super) fn new(bytes: Vec<u8>) -> Self {
        Self { bytes, parsed: OnceLock::new() }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// What `parse` makes of it. It is only called for the first resource that needs it, while others wait.
    pub fn parsed<T: Send + Sync + 'static>(&self, parse: impl Fn(&[u8]) -> T) -> Arc<T> {
        let parsed = self.parsed.get_or_init(|| Arc::new(parse(&self.bytes))).clone();
        // Of another type only if two kinds of loaders used the same one
        parsed.downcast().unwrap_or_else(|_| Arc::new(parse(&self.bytes)))
    }
}
