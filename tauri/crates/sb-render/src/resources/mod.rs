//! Loads models, textures, collision and navmeshes of a project, and keeps them for as long as someone uses them.
//!
//! ```ignore
//! let loaders = Loaders::default().with(|data, context| ModelResource::load(data, context));
//! let resources = Resources::new(project, gpu, tables, loaders, settings)?;
//! let pool = resources.default_pool();
//! pool.load_container(path, &LoadOptions::default());
//! let model = pool.find::<ModelResource>("c1234");
//! let listener = model.listen(AccessLevel::Drawing, |change| …);
//! ```
//!
//! A [`Pool`] finds resources by name. What it has comes from [`Container`]s, which are loaded as a whole or in part. A [`Handle`]
//! stands for one resource, before it is loaded, while it is there and after. A loaded resource says itself what
//! else it needs: a model asks the pool for its textures, and [`Resources::load_missing_textures`] looks for those that no
//! loaded container had.
//!
//! # Threads
//!
//! A file goes from `resources read N`, which open containers and take out what is wanted, to `resources parse N`, which make
//! resources of it, and on to `resources deliver`, which puts them into their pools and calls the listeners. `resources uploads`
//! waits for the graphics card. Readers wait while too much is in memory. The others never wait for a reader, so there is
//! always someone who makes room. Nobody waits while holding a lock, and every way out of a load, also a panic, gives back
//! its memory and ends the load.

mod budget;
mod classify;
mod container;
mod delivery;
mod handle;
mod job;
mod kind;
mod load;
mod loaders;
mod manager;
mod missing;
mod model_source;
mod options;
mod parse;
mod pool;
mod pool_state;
mod progress;
mod queue;
mod read;
mod slot;
mod stored;
#[cfg(test)]
mod tests;
mod texture_source;
mod uploads;

use crate::textures::TextureResource;

pub use budget::LoadingMemory;
pub use container::{Container, ContainerError};
pub use handle::{Change, Handle};
pub use kind::{AccessLevel, Kind, Kinds, Resource};
pub use load::Load;
pub use loaders::{Compendium, LoadContext, Loaders, Source};
pub use manager::Resources;
pub use options::{LoadOptions, LoadSettings, MissingTextures, Names};
pub use pool::{OwnedPool, Pool, PoolEntry};
pub(crate) use progress::ProgressWatch;
pub use progress::{Category, CategoryState, Progress, Session};
pub use slot::{Listener, Use};
pub use stored::{containers_by_name, StoredFiles};
pub use texture_source::ReadTextureError;

impl Resource for TextureResource {
    const KIND: Kind = Kind::Texture;
}
