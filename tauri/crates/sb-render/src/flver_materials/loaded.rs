//! A material whose record is on the graphics card, and follows its textures as they come and go

use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

use parking_lot::Mutex;
use sb_project::locators::upgraded_texture;

use super::{CustomizeValues, FlverMaterial, MaterialTexture, TextureIndex, ENTRY_SIZE};
use crate::gpu_core::{BufferSlot, OutOfMemory};
use crate::resources::{AccessLevel, Change, Handle, Listener, Pool, Use};
use crate::scene_core::SceneResources;
use crate::textures::{TextureKind, TextureResource};

/// A [`FlverMaterial`] in [`SceneResources::materials`]. It uses its textures, so they stay for as long as it is there.
pub struct LoadedMaterial {
    material: FlverMaterial,
    shared: Arc<Shared>,
}

/// What the listeners of the textures change
struct Shared {
    slot: BufferSlot,
    state: Mutex<State>,
}

struct State {
    bound: BTreeMap<MaterialTexture, Bound>,
    /// Rises with every texture that is bound, for a listener to know whether the place is still its own
    bindings: u64,
    is_textured: bool,
    /// With the values as they are now
    material: FlverMaterial,
    /// What was written last
    record: Vec<u8>,
}

enum Bound {
    /// Loaded, or to be loaded
    Resource {
        number: u64,
        handle: Handle<TextureResource>,
        texture: Option<Arc<TextureResource>>,
        /// `None` only while it is being bound
        listening: Option<(Listener, Use)>,
    },
    /// Not of a file: someone draws to it
    Index(u16),
}

impl Bound {
    fn index(&self) -> Option<TextureIndex> {
        match self {
            // One of another kind is in another table
            Self::Resource { texture, .. } => texture
                .as_ref()
                .filter(|texture| texture.slot.kind() == TextureKind::D2)
                .map(|texture| TextureIndex { index: texture.slot.index(), is_srgb: texture.legacy_srgb_bc1 }),
            Self::Index(index) => Some(TextureIndex { index: *index, is_srgb: false }),
        }
    }
}

impl Shared {
    /// Changes something and sends what became of it, if that is different. What was there before is dropped without the lock,
    /// as a pool is told of the end of a use.
    fn change<R>(&self, change: impl FnOnce(&mut State) -> R) -> R {
        let mut state = self.state.lock();
        let result = change(&mut state);
        let record = state.record();
        if record != state.record {
            self.slot.write(&record);
            state.record = record;
        }
        result
    }

    fn arrived(&self, place: MaterialTexture, own: u64, change: Change<TextureResource>) {
        let new = match change {
            Change::Loaded(texture) => Some(texture),
            Change::Unloaded => None,
        };
        let _before = self.change(|state| match state.bound.get_mut(&place) {
            Some(Bound::Resource { number, texture, .. }) if *number == own => std::mem::replace(texture, new),
            _ => new,
        });
    }
}

impl State {
    fn record(&self) -> Vec<u8> {
        let texture = |place| self.bound.get(&place).filter(|_| self.is_textured)?.index();
        self.material.record(texture)
    }
}

impl LoadedMaterial {
    /// Puts the record on the card and asks `pool` for the textures. Until they are there the material looks as it does without
    /// them.
    pub fn new(scene: &SceneResources, pool: &Pool, material: FlverMaterial) -> Result<Self, OutOfMemory> {
        let loaded = Self::without_textures(scene, material)?;
        for (place, name) in loaded.material.textures() {
            loaded.set_texture(place, Some(pool.find(upgraded_texture(pool.project(), name))));
        }
        Ok(loaded)
    }

    pub(crate) fn without_textures(scene: &SceneResources, material: FlverMaterial) -> Result<Self, OutOfMemory> {
        let state = State {
            bound: BTreeMap::new(),
            bindings: 0,
            is_textured: true,
            record: material.record(|_| None),
            material: material.clone(),
        };
        let slot = scene.materials.allocate(state.record.len() as u64, ENTRY_SIZE)?;
        slot.write(&state.record);
        let shared = Arc::new(Shared { slot, state: Mutex::new(state) });
        Ok(Self { material, shared })
    }

    /// As its files have it, whatever was changed since
    pub fn material(&self) -> &FlverMaterial {
        &self.material
    }

    /// For [`InstanceData::material`](crate::scene_core::InstanceData::material)
    pub fn index(&self) -> u32 {
        self.shared.slot.index(ENTRY_SIZE)
    }

    /// The texture at a place, whether it is loaded or not
    pub fn texture(&self, place: MaterialTexture) -> Option<Handle<TextureResource>> {
        match self.shared.state.lock().bound.get(&place) {
            Some(Bound::Resource { handle, .. }) => Some(handle.clone()),
            _ => None,
        }
    }

    /// Puts another texture at a place, or none. It is taken when it is loaded, so it can be one that isn't yet. Nothing
    /// happens if it is there already.
    pub fn set_texture(&self, place: MaterialTexture, texture: Option<Handle<TextureResource>>) {
        let Some(handle) = texture else {
            let _before = self.shared.change(|state| state.bound.remove(&place));
            return;
        };
        let bound = self.shared.change(|state| {
            let is_same = |bound: &Bound| matches!(bound, Bound::Resource { handle: old, .. } if *old == handle);
            if state.bound.get(&place).is_some_and(is_same) {
                return None;
            }
            state.bindings += 1;
            let number = state.bindings;
            let new = Bound::Resource { number, handle: handle.clone(), texture: handle.get(), listening: None };
            Some((number, state.bound.insert(place, new)))
        });
        let Some((own, _before)) = bound else { return };

        let shared: Weak<Shared> = Arc::downgrade(&self.shared);
        let listener = handle.listen(AccessLevel::Drawing, move |change| {
            if let Some(shared) = shared.upgrade() {
                shared.arrived(place, own, change);
            }
        });
        let mut new = Some((listener, handle.acquire()));
        // Someone else may have been faster with another one. Then this is dropped, after the lock.
        if let Some(Bound::Resource { number, listening, .. }) = self.shared.state.lock().bound.get_mut(&place) {
            if *number == own {
                *listening = new.take();
            }
        }
    }

    /// Puts a texture at a place that isn't of a file, by its place in the [`TextureTables`](crate::textures::TextureTables).
    /// The caller keeps it there. The FaceGen Editor draws faces to one.
    pub fn set_drawn_texture(&self, place: MaterialTexture, index: u16) {
        let _before = self.shared.change(|state| state.bound.insert(place, Bound::Index(index)));
    }

    /// Without textures the material looks as if none was found: `Viewport_Enable_Texturing`, for materials that were loaded
    /// with them.
    pub fn set_textured(&self, is_textured: bool) {
        self.shared.change(|state| state.is_textured = is_textured);
    }

    pub fn customize(&self) -> Option<CustomizeValues> {
        self.shared.state.lock().material.customize.clone()
    }

    /// Tint a private character material. [`Self::material`] keeps its
    /// original colour so successive edits never compound the tint.
    pub fn set_diffuse(&self, diffuse: [f32; 4]) {
        self.shared.change(|state| state.material.diffuse = diffuse);
    }

    /// Changes the colours of a character. Nothing happens if the material has none.
    pub fn set_customize(&self, values: CustomizeValues) {
        self.shared.change(|state| {
            if let Some(customize) = &mut state.material.customize {
                *customize = values;
            }
        });
    }

    /// How far through its animation a material is that a cutscene moves the vertices of, from 0 to 1. The animation is in the
    /// textures [`VatPosition`](MaterialTexture::VatPosition) and [`VatNormal`](MaterialTexture::VatNormal).
    pub fn set_animation_time(&self, time: f32) {
        self.shared.change(|state| state.material.animation_time = time);
    }
}
