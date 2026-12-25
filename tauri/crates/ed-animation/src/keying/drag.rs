//! What a drag in the timeline does to the selected keys.

use std::collections::{BTreeMap, BTreeSet};

use sb_clip::editable::{KeyTrack, OffsetKey};
use sb_contract::timeline::{Drag, ItemId};
use sb_contract::{AppError, Result};

use super::edits::Step;
use super::timeline::keys_of;
use super::{last_frame, Key, Tracks};

/// A key at a place where another one is dropped is replaced. An error when two of the dragged keys would come together.
pub(super) fn dragged(tracks: &Tracks, selected: &BTreeSet<Key>, drag: &Drag, clip_name: &str) -> Result<Option<Step>> {
    let Some((first, last)) = selected.iter().map(|key| key.1).min().zip(selected.iter().map(|key| key.1).max()) else {
        return Ok(None);
    };
    // Its press may have been refused. One that isn't there is from before the last step
    let ItemId::Text(id) = drag.id() else { return Ok(None) };
    let held = keys_of(tracks, id);
    if !held.is_empty() && held.iter().all(|key| !selected.contains(key)) {
        return Ok(None);
    }
    let (words, count, end) = (tracks.words, selected.len(), last_frame(tracks.clip));
    let (copy, name, to): (_, _, Box<dyn Fn(i32) -> i32>) = match *drag {
        Drag::Move { by, copy, .. } => {
            let by = (by.round_ties_even() as i32).clamp(-first, (end - last).max(-first));
            let key = if copy { "ANIM_Action_Copy_Keys" } else { "ANIM_Action_Move_Keys" };
            (copy, words.format(key, &[&count, &by, &clip_name]), Box::new(move |frame| frame + by))
        }
        Drag::Scale { pivot, factor, copy, .. } => {
            let name = words.format("ANIM_Action_Scale_Keys", &[&count, &(pivot.round_ties_even() as i32), &clip_name]);
            let to = move |frame: i32| {
                let at = pivot + (f64::from(frame) - pivot) * factor.max(0.0);
                (at.round_ties_even() as i32).clamp(0, end)
            };
            (copy, name, Box::new(to))
        }
        Drag::Start { .. } | Drag::End { .. } => return Ok(None),
    };
    if selected.iter().all(|(_, frame)| to(*frame) == *frame) {
        return Ok(None);
    }

    let mut dropped: BTreeMap<KeyTrack, BTreeMap<i32, OffsetKey>> = BTreeMap::new();
    for (track, keys) in &tracks.clip.active().keys {
        for key in keys.iter().filter(|key| selected.contains(&(*track, key.frame))) {
            let frame = to(key.frame);
            if dropped.entry(*track).or_default().insert(frame, OffsetKey { frame, ..*key }).is_some() {
                return Err(AppError::conflict(words.format("ANIM_Timeline_Scale_Collision", &[&tracks.name(*track)])));
            }
        }
    }
    let placed = dropped.iter().flat_map(|(track, keys)| keys.keys().map(|frame| (*track, *frame))).collect();
    let clip = tracks.clip.edited(|clip| {
        let all = &mut clip.active_mut().keys;
        for (track, new) in dropped {
            let Some(keys) = all.get_mut(&track) else { continue };
            keys.retain(|key| !new.contains_key(&key.frame) && (copy || !selected.contains(&(track, key.frame))));
            keys.extend(new.into_values());
            keys.sort_by_key(|key| key.frame);
        }
    });
    Ok(Some(Step { clip, name, keys: Some(placed) }))
}
