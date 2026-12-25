//! The layers of keys on a clip (`AnimationLayersTool.cs`).

use std::collections::BTreeSet;

use sb_clip::editable::{EditableClip, KeyTrack};
use sb_contract::{AppError, Project, Registry, Result};
use sb_edit::Edit;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::some;
use crate::bank::{edit_clip, editable_clip, live_clip, opened, OfClip};
use crate::keying::{bone_sets, edits::current, load, Tracks};

pub(super) fn register(r: &mut Registry) {
    r.task("animation/layers", |cx, args: OfClip| {
        load(&cx, args.clip)?;
        cx.read(|project| layers(project, args.clip))
    });
    r.edit("animation/layers/edit", |project, args: EditLayers| {
        let clip = current(project, args.clip)?;
        if let Some((clip, name)) = step(project, args.clip, &clip, args.edit)? {
            edit_clip(project, args.clip, clip, name)?;
        }
        Ok(())
    });
    r.edit("animation/layers/live", |project, args: EditLayers| {
        let clip = current(project, args.clip)?;
        if let Some((clip, _)) = step(project, args.clip, &clip, args.edit)? {
            live_clip(project, args.clip, clip)?;
        }
        Ok(())
    });
}

/// The layers in the order that they are put on the clip.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationLayers")]
#[serde(rename_all = "camelCase")]
struct Layers {
    clip: u32,
    /// Another one after each step.
    version: u32,
    layers: Vec<Layer>,
    active: usize,
    /// How many of the selected bones can be in a mask. The root motion is one, too.
    selected: usize,
    sets: Vec<SetOfTracks>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationLayer")]
struct Layer {
    name: String,
    mute: bool,
    solo: bool,
    /// Whether it does anything: it isn't muted, and no other one is solo.
    used: bool,
    weight: f32,
    keys: usize,
    /// Null when it is for all bones.
    mask: Option<Mask>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationLayerMask")]
struct Mask {
    /// How many are in it, with the root motion.
    count: usize,
    root: bool,
    /// The first of them.
    names: Vec<String>,
}

/// A set of bones.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationSetOfTracks")]
struct SetOfTracks {
    name: String,
    /// Those that the clip moves.
    count: usize,
}

fn layers(project: &Project, id: u32) -> Result<Layers> {
    let open = opened(project)?;
    let clip = editable_clip(project, id)?;
    let tracks = Tracks::new(open, &clip);
    let any_solo = clip.layers.iter().any(|layer| layer.solo);
    let mask = |mask: &BTreeSet<KeyTrack>| {
        let names: Vec<_> = mask.iter().map(|track| tracks.name(*track)).collect();
        Mask { count: mask.len(), root: mask.contains(&KeyTrack::Root), names: some(&names, 20) }
    };
    let layers = clip.layers.iter().map(|layer| Layer {
        name: layer.name.clone(),
        mute: layer.mute,
        solo: layer.solo,
        used: !layer.mute && (layer.solo || !any_solo),
        weight: layer.weight,
        keys: layer.key_count(),
        mask: layer.mask.as_ref().map(mask),
    });
    let sets = bone_sets(project)?.into_iter().map(|set| SetOfTracks {
        count: set.bones.iter().filter_map(|bone| tracks.of(*bone)).collect::<BTreeSet<_>>().len(),
        name: set.name,
    });
    Ok(Layers {
        clip: id,
        version: project.documents().version(open.doc).unwrap_or_default(),
        layers: layers.collect(),
        active: clip.active_layer,
        selected: tracks.selected(project).len(),
        sets: sets.collect(),
    })
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "EditAnimationLayers")]
struct EditLayers {
    clip: u32,
    edit: LayerEdit,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
enum LayerEdit {
    /// Keys are set on it from now on.
    Activate {
        layer: usize,
    },
    Mute {
        layer: usize,
        on: bool,
    },
    Solo {
        layer: usize,
        on: bool,
    },
    /// 0 for nothing of its keys, 1 for all.
    Weight {
        layer: usize,
        weight: f32,
    },
    /// An empty one on top.
    Add,
    Duplicate {
        layer: usize,
    },
    /// The only one loses its keys instead.
    Remove {
        layer: usize,
    },
    Move {
        layer: usize,
        to: usize,
    },
    Rename {
        layer: usize,
        name: String,
    },
    Mask {
        layer: usize,
        change: MaskChange,
    },
}

/// What a layer is for.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "LayerMaskChange")]
#[serde(tag = "kind")]
enum MaskChange {
    /// The selected bones.
    Set,
    Add,
    Remove,
    /// The bones of a set, by its place in the list.
    FromSet {
        set: usize,
    },
    Root {
        on: bool,
    },
    /// All bones.
    Clear,
}

/// `None` when there is nothing to change.
fn step(project: &Project, id: u32, clip: &EditableClip, edit: LayerEdit) -> Result<Option<(EditableClip, String)>> {
    let open = opened(project)?;
    let words = &open.character.format.words;
    let clip_name = open.source(id)?.name.as_str();
    let layer = |layer: usize| {
        let found = clip.layers.get(layer).map(|found| (found, found.name.as_str()));
        found.ok_or_else(|| AppError::not_found("The layer isn't there any more"))
    };
    let free = |name: &str| {
        let numbered = (2..).map(|number| format!("{name} {number}"));
        let mut names = std::iter::once(name.to_owned()).chain(numbered);
        names.find(|name| clip.layer_named(name).is_none()).unwrap_or_default()
    };

    Ok(match edit {
        LayerEdit::Activate { layer: at } => {
            let (_, name) = layer(at)?;
            let title = || words.format("ANIM_Action_Layer_Active", &[&name, &clip_name]);
            (at != clip.active_layer).then(|| (clip.with_active_layer(at), title()))
        }
        LayerEdit::Mute { layer: at, on } => {
            let (now, name) = layer(at)?;
            let key = if on { "ANIM_Action_Layer_Mute" } else { "ANIM_Action_Layer_Unmute" };
            let muted = || clip.with_layer(at, |layer| layer.mute = on);
            (now.mute != on).then(|| (muted(), words.format(key, &[&name, &clip_name])))
        }
        LayerEdit::Solo { layer: at, on } => {
            let (now, name) = layer(at)?;
            let key = if on { "ANIM_Action_Layer_Solo" } else { "ANIM_Action_Layer_Unsolo" };
            let alone = || clip.with_layer(at, |layer| layer.solo = on);
            (now.solo != on).then(|| (alone(), words.format(key, &[&name, &clip_name])))
        }
        LayerEdit::Weight { layer: at, weight } => {
            let (now, name) = layer(at)?;
            if !weight.is_finite() || weight < 0.0 {
                return Err(AppError::invalid("A weight is a number from 0 on"));
            }
            let value = format!("{weight:.2}");
            let title = || words.format("ANIM_Action_Layer_Weight", &[&name, &value, &clip_name]);
            ((now.weight - weight).abs() > 1e-5).then(|| (clip.with_layer(at, |layer| layer.weight = weight), title()))
        }
        LayerEdit::Add => {
            let name = free(words.get("ANIM_Layers_New_Name"));
            Some((clip.with_new_layer(name), words.format("ANIM_Action_Layer_Add", &[&clip_name])))
        }
        LayerEdit::Duplicate { layer: at } => {
            let (_, name) = layer(at)?;
            let title = words.format("ANIM_Action_Layer_Duplicate", &[&name, &clip_name]);
            Some((clip.with_duplicated_layer(at, free(name)), title))
        }
        LayerEdit::Remove { layer: at } => {
            let (_, name) = layer(at)?;
            Some((clip.without_layer(at), words.format("ANIM_Action_Layer_Remove", &[&name, &clip_name])))
        }
        LayerEdit::Move { layer: at, to } => {
            let (_, name) = layer(at)?;
            let to = to.min(clip.layers.len() - 1);
            let title = || words.format("ANIM_Action_Layer_Move", &[&name, &clip_name]);
            (at != to).then(|| (clip.with_layer_moved(at, to), title()))
        }
        LayerEdit::Rename { layer: at, name: new } => {
            let (_, name) = layer(at)?;
            let new = new.trim();
            let title = || words.format("ANIM_Action_Layer_Rename", &[&name, &new, &clip_name]);
            let renamed = || clip.with_layer(at, |layer| new.clone_into(&mut layer.name));
            (!new.is_empty() && new != name).then(|| (renamed(), title()))
        }
        LayerEdit::Mask { layer: at, change } => {
            let (now, name) = layer(at)?;
            let mask = changed_mask(project, &Tracks::new(open, clip), now.mask.as_ref(), change)?;
            let key = if mask.is_some() { "ANIM_Action_Layer_Mask" } else { "ANIM_Action_Layer_Mask_Clear" };
            let count = mask.as_ref().map_or(0, BTreeSet::len);
            let is_other = now.mask != mask;
            let title = words.format(key, &[&name, &count, &clip_name]);
            is_other.then(|| (clip.with_layer(at, |layer| layer.mask = mask), title))
        }
    })
}

fn changed_mask(
    project: &Project,
    tracks: &Tracks,
    now: Option<&BTreeSet<KeyTrack>>,
    change: MaskChange,
) -> Result<Option<BTreeSet<KeyTrack>>> {
    let selected = || {
        let selected: BTreeSet<_> = tracks.selected(project).into_iter().collect();
        let nothing = || AppError::invalid("No bones are selected that the clip moves");
        (!selected.is_empty()).then_some(selected).ok_or_else(nothing)
    };
    let mut mask = now.cloned().unwrap_or_default();
    match change {
        MaskChange::Set => mask = selected()?,
        MaskChange::Add => mask.extend(selected()?),
        // Without a mask it would become one of nothing
        MaskChange::Remove | MaskChange::Root { .. } if now.is_none() => return Ok(None),
        MaskChange::Remove => {
            let gone = selected()?;
            mask.retain(|track| !gone.contains(track));
        }
        MaskChange::FromSet { set } => {
            let sets = bone_sets(project)?;
            let set = sets.get(set).ok_or_else(|| AppError::not_found("The set isn't there any more"))?;
            mask = set.bones.iter().filter_map(|bone| tracks.of(*bone)).collect();
            if mask.is_empty() {
                return Err(AppError::invalid("The clip moves no bone of the set"));
            }
        }
        MaskChange::Root { on: true } => drop(mask.insert(KeyTrack::Root)),
        MaskChange::Root { on: false } => drop(mask.remove(&KeyTrack::Root)),
        MaskChange::Clear => return Ok(None),
    }
    Ok(Some(mask))
}
