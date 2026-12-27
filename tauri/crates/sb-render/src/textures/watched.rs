use parking_lot::Mutex;

use super::{TextureKind, TextureResource};
use crate::resources::{AccessLevel, Handle, Listener, Use};

/// The textures that a record of the materials names. It has them loaded and asks for a new record when one comes or goes.
pub(crate) struct WatchedTextures<const N: usize>(Mutex<[Option<Watched>; N]>);

struct Watched {
    handle: Handle<TextureResource>,
    _listening: (Listener, Use),
}

impl<const N: usize> Default for WatchedTextures<N> {
    fn default() -> Self {
        Self(Mutex::new([const { None }; N]))
    }
}

impl<const N: usize> WatchedTextures<N> {
    /// Watches these in place of those before. Each of `refresher` is called on whatever thread changes the texture.
    pub fn watch<R: Fn() + Send + 'static>(
        &self,
        wanted: [Option<Handle<TextureResource>>; N],
        refresher: impl Fn() -> R,
    ) {
        let mut watched = self.0.lock();
        let mut before = Vec::new();
        for (watched, wanted) in watched.iter_mut().zip(wanted) {
            if watched.as_ref().map(|watched| &watched.handle) == wanted.as_ref() {
                continue;
            }
            let new = wanted.map(|handle| {
                let refresh = refresher();
                let listener = handle.listen(AccessLevel::Drawing, move |_| refresh());
                Watched { _listening: (listener, handle.acquire()), handle }
            });
            before.push(std::mem::replace(watched, new));
        }
        // They tell their pool, which may call someone
        drop(watched);
    }
}

/// The place of a flat texture in the tables, or 0 while there is none
pub(crate) fn number_of(texture: &Option<Handle<TextureResource>>) -> u32 {
    let loaded = texture.as_ref().and_then(Handle::get);
    let flat = loaded.filter(|texture| texture.slot.kind() == TextureKind::D2);
    flat.map_or(0, |texture| texture.slot.index().into())
}
