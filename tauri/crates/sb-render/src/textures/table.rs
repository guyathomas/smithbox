use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::Arc;

use parking_lot::Mutex;
use wgpu::TextureView;

use super::{defaults, TableStats, TextureKind};
use crate::gpu_core::Gpu;

pub(super) type Callback = Box<dyn FnOnce() + Send>;

/// The textures of one kind, by the index that shaders use
pub(super) struct Table {
    pub(super) kind: TextureKind,
    pub(super) size: u32,
    /// Whether every slot must be bound
    fill_up: bool,
    /// Counts what shaders have to see, once it is in `state`
    changes: Arc<AtomicU64>,
    state: Mutex<State>,
}

struct State {
    /// `None` is free
    entries: Vec<Option<Entry>>,
    /// The lowest goes first, so that few textures have to be bound
    free: BinaryHeap<Reverse<u16>>,
}

#[derive(Default)]
struct Entry {
    texture: Option<(wgpu::Texture, TextureView)>,
    waiting: Vec<Callback>,
}

impl State {
    /// How many textures are bound: up to the last slot that is filled
    fn bound(&self) -> usize {
        let is_filled = |entry: &Option<Entry>| entry.as_ref().is_some_and(|entry| entry.texture.is_some());
        self.entries.iter().rposition(is_filled).map_or(0, |last| last + 1)
    }

    fn entry(&mut self, index: u16) -> Option<&mut Entry> {
        self.entries.get_mut(usize::from(index))?.as_mut()
    }
}

impl Table {
    /// With its default textures, which are never freed
    pub(super) fn new(gpu: &Gpu, kind: TextureKind, size: u32, fill_up: bool, changes: &Arc<AtomicU64>) -> Self {
        let textures = defaults::textures(gpu, kind).into_iter();
        let entries: Vec<_> = textures.map(|texture| Some(Entry { texture: Some(texture), waiting: vec![] })).collect();
        // Materials have 16 bits for an index
        let size = size.clamp(entries.len() as u32, 1 << 16);
        let state = Mutex::new(State { entries, free: BinaryHeap::new() });
        Self { kind, size, fill_up, changes: changes.clone(), state }
    }

    pub(super) fn reserve(&self) -> Option<u16> {
        let mut state = self.state.lock();
        let index = match state.free.pop() {
            Some(Reverse(index)) => index,
            None if state.entries.len() < self.size as usize => {
                state.entries.push(None);
                (state.entries.len() - 1) as u16
            }
            None => return None,
        };
        state.entries[usize::from(index)] = Some(Entry::default());
        Some(index)
    }

    pub(super) fn free(&self, index: u16) {
        let mut state = self.state.lock();
        let entry = state.entries[usize::from(index)].take();
        if entry.as_ref().is_some_and(|entry| entry.texture.is_some()) {
            self.changes.fetch_add(1, SeqCst);
        }
        state.free.push(Reverse(index));
        drop(state);
        // Only now, since the callbacks in it can own slots
        drop(entry);
    }

    /// Returns who waited for it
    pub(super) fn fill(&self, index: u16, texture: wgpu::Texture, view: TextureView) -> Vec<Callback> {
        let mut state = self.state.lock();
        let Some(entry) = state.entry(index) else { return Vec::new() };
        entry.texture = Some((texture, view));
        self.changes.fetch_add(1, SeqCst);
        std::mem::take(&mut entry.waiting)
    }

    pub(super) fn wait(&self, index: u16, callback: Callback) -> bool {
        match self.state.lock().entry(index) {
            Some(entry) if entry.texture.is_none() => {
                entry.waiting.push(callback);
                true
            }
            _ => false,
        }
    }

    pub(super) fn texture(&self, index: u16) -> Option<wgpu::Texture> {
        self.state.lock().entry(index)?.texture.as_ref().map(|(texture, _)| texture.clone())
    }

    /// What to bind, with the default texture in slots that aren't filled
    pub(super) fn views(&self) -> Vec<TextureView> {
        let state = self.state.lock();
        let count = if self.fill_up { self.size as usize } else { state.bound() };
        let view = |index: usize| {
            let entry = state.entries.get(index)?.as_ref()?;
            entry.texture.as_ref().map(|(_, view)| view)
        };
        (0..count).filter_map(|index| view(index).or_else(|| view(0)).cloned()).collect()
    }

    pub(super) fn stats(&self) -> TableStats {
        let state = self.state.lock();
        let taken = (state.entries.len() - state.free.len()) as u32;
        let bound = if self.fill_up { self.size } else { state.bound() as u32 };
        TableStats { size: self.size, taken, bound }
    }
}
