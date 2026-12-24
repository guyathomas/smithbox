//! Changes to the layers of a clip and their keys.

use std::sync::Arc;

use super::{EditableClip, KeyEase, KeyTrack, OffsetKey, OffsetLayer};

impl EditableClip {
    /// With an empty layer on top, which is the active one.
    pub fn with_new_layer(&self, name: impl Into<String>) -> Self {
        self.edited(|clip| {
            clip.active_layer = clip.layers.len();
            clip.layers.push(Arc::new(OffsetLayer::new(name)));
        })
    }

    /// With a copy of a layer above it, which is the active one.
    pub fn with_duplicated_layer(&self, layer: usize, name: impl Into<String>) -> Self {
        self.edited(|clip| {
            let copy = OffsetLayer { name: name.into(), ..OffsetLayer::clone(&clip.layers[layer]) };
            clip.layers.insert(layer + 1, Arc::new(copy));
            clip.active_layer = layer + 1;
        })
    }

    /// Without a layer. If it is the only one, it loses its keys and settings instead.
    pub fn without_layer(&self, layer: usize) -> Self {
        self.edited(|clip| {
            if clip.layers.len() == 1 {
                clip.layers[0] = Arc::new(OffsetLayer::new(clip.layers[0].name.clone()));
                return;
            }
            clip.layers.remove(layer);
            if clip.active_layer > layer {
                clip.active_layer -= 1;
            }
        })
    }

    /// With a layer in the place of another. If one of the two is the active one, it stays that.
    pub fn with_layer_moved(&self, layer: usize, to: usize) -> Self {
        self.edited(|clip| {
            let to = to.min(clip.layers.len() - 1);
            let moved = clip.layers.remove(layer);
            clip.layers.insert(to, moved);
            if clip.active_layer == layer {
                clip.active_layer = to;
            } else if clip.active_layer == to {
                clip.active_layer = layer;
            }
        })
    }

    /// With something of a layer changed.
    pub fn with_layer(&self, layer: usize, change: impl FnOnce(&mut OffsetLayer)) -> Self {
        self.edited(|clip| change(Arc::make_mut(&mut clip.layers[layer])))
    }

    pub fn with_active_layer(&self, layer: usize) -> Self {
        self.edited(|clip| clip.active_layer = layer)
    }

    /// With a key on the active layer, in place of one at the same frame. If it has no ease, it gets that of the one it
    /// replaces.
    pub fn with_key(&self, track: KeyTrack, mut key: OffsetKey) -> Self {
        self.edited(|clip| {
            let keys = clip.active_mut().keys.entry(track).or_default();
            let replaced = keys.iter().find(|old| old.frame == key.frame);
            key.ease = key.ease.or(replaced.and_then(|old| old.ease));
            keys.retain(|old| old.frame != key.frame);
            let at = keys.partition_point(|old| old.frame < key.frame);
            keys.insert(at, key);
        })
    }

    /// Without the key at a frame of the active layer.
    pub fn without_key(&self, track: KeyTrack, frame: i32) -> Self {
        self.edited(|clip| {
            if let Some(keys) = clip.active_mut().keys.get_mut(&track) {
                keys.retain(|key| key.frame != frame);
            }
        })
    }

    /// Without the active layer's keys on a track, or on all with `None`.
    pub fn without_keys(&self, track: Option<KeyTrack>) -> Self {
        self.edited(|clip| {
            let keys = &mut clip.active_mut().keys;
            match track {
                Some(track) => drop(keys.remove(&track)),
                None => keys.clear(),
            }
        })
    }

    /// With another ease for the keys that have none of their own.
    pub fn with_ease(&self, ease: KeyEase) -> Self {
        self.edited(|clip| clip.ease = ease)
    }

    /// With another ease for some keys of the active layer, `None` for the clip's. Those it doesn't have are left out.
    pub fn with_key_ease(&self, keys: impl IntoIterator<Item = (KeyTrack, i32)>, ease: Option<KeyEase>) -> Self {
        self.edited(|clip| {
            let all = &mut clip.active_mut().keys;
            for (track, frame) in keys {
                let key = all.get_mut(&track).and_then(|keys| keys.iter_mut().find(|key| key.frame == frame));
                if let Some(key) = key {
                    key.ease = ease;
                }
            }
        })
    }
}
