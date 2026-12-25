//! The same change for all clips that are picked together, in one step (`AnimationBatchTool.cs`).

use std::sync::Arc;

use sb_clip::editable::EditableClip;
use sb_contract::{AppError, Project, Registry, Result, TaskContext};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bank::{edit_clips, opened, readable_clip};
use crate::keying::clipboard::{paste_offsets, Clipboard};
use crate::keying::state::CopiedInfo;
use crate::page::batch;

pub(super) fn register(r: &mut Registry) {
    r.query("animation/batch", |project, (): ()| state(project));
    r.task("animation/batch/edit", |cx, edit: BatchEdit| run(&cx, edit));
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationBatch")]
struct State {
    /// The names of the clips that are picked together. None when there are less than two.
    clips: Vec<String>,
    copied: Option<CopiedInfo>,
}

fn state(project: &Project) -> Result<State> {
    let open = opened(project)?;
    let names = batch(project).into_iter().map(|clip| Ok(open.source(clip)?.name.clone()));
    Ok(State { clips: names.collect::<Result<_>>()?, copied: CopiedInfo::of(project) })
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "AnimationBatchEdit")]
#[serde(tag = "kind")]
enum BatchEdit {
    /// Puts the keys into the frames.
    Speed { speed: f32 },
    /// Clips without root motion stay as they are.
    RootMotion { ground: f32, vertical: f32, turn: f32 },
    /// The copied offsets as keys, in the last frame of a clip that is shorter.
    Paste {
        frame: i32,
        /// Goes on the layer with this name, which a clip without one gets. Empty for the active one.
        layer: String,
    },
    /// Clips without a layer of this name stay as they are.
    LayerWeight { layer: String, weight: f32 },
}

fn run(cx: &TaskContext, edit: BatchEdit) -> Result<()> {
    let (words, clips) = cx.read(|project| {
        let open = opened(project)?;
        let named = |clip: u32| Ok((clip, open.source(clip)?.name.clone()));
        let clips = batch(project).into_iter().map(named).collect::<Result<Vec<_>>>()?;
        Ok((open.character.format.words.clone(), clips))
    })?;
    if clips.is_empty() {
        return Err(AppError::invalid(words.get("ANIM_Batch_Hint")));
    }
    let (count, two) = (clips.len(), |value: f32| format!("{value:.2}"));
    let title = match &edit {
        BatchEdit::Speed { speed } => words.format("ANIM_Action_Batch_Speed", &[&count, &two(*speed)]),
        BatchEdit::RootMotion { ground, vertical, turn } => {
            words.format("ANIM_Action_Batch_Root", &[&count, &two(*ground), &two(*vertical), &two(*turn)])
        }
        BatchEdit::Paste { frame, .. } => {
            let copied = cx.read(|project| {
                let clipboard = project.parts.get::<Clipboard>().ok();
                Ok(clipboard.and_then(|clipboard| clipboard.offsets.as_ref()).map(|copied| copied.offsets.len()))
            })?;
            let copied = copied.ok_or_else(|| AppError::invalid(words.get("ANIM_Clipboard_Empty")))?;
            words.format("ANIM_Action_Batch_Paste", &[&copied, &count, frame])
        }
        BatchEdit::LayerWeight { layer, weight } => {
            words.format("ANIM_Action_Batch_Layer_Weight", &[&layer.trim(), &two(*weight), &count])
        }
    };
    cx.title(title.clone());

    let mut skipped: Vec<String> = Vec::new();
    let mut results: Vec<(u32, Arc<EditableClip>, EditableClip)> = Vec::new();
    for (at, (id, name)) in clips.iter().enumerate() {
        cx.progress(at, count)?;
        let result = readable_clip(cx, *id).and_then(|clip| Ok((changed(cx, &clip, &edit, &mut skipped)?, clip)));
        match result {
            Ok((Some(result), clip)) => results.push((*id, clip, result)),
            Ok((None, _)) => {}
            // The others are done all the same
            Err(error) => tracing::error!("{}", words.format("ANIM_Op_Failed", &[name, &error.message])),
        }
    }

    let done = results.len();
    cx.edit(|project| {
        let open = opened(project)?;
        let is_same =
            |(id, before, _): &(u32, Arc<EditableClip>, _)| open.edited(*id).is_none_or(|now| Arc::ptr_eq(now, before));
        if !results.iter().all(is_same) {
            return Err(AppError::conflict("The clips were changed meanwhile"));
        }
        if !results.is_empty() {
            edit_clips(project, results.into_iter().map(|(id, _, clip)| (id, clip)).collect(), title)?;
        }
        Ok(())
    })?;
    if !skipped.is_empty() {
        tracing::error!("{}", words.format("ANIM_Batch_Paste_Skipped", &[&skipped.join(", ")]));
    }
    tracing::info!("{}", words.format("ANIM_Batch_Done", &[&done, &(count - done)]));
    Ok(())
}

/// `None` for a clip that it isn't for.
fn changed(
    cx: &TaskContext,
    clip: &EditableClip,
    edit: &BatchEdit,
    skipped: &mut Vec<String>,
) -> Result<Option<EditableClip>> {
    let failed = |error: sb_io::Error| AppError::invalid(error.to_string());
    Ok(match edit {
        BatchEdit::Speed { speed } => Some(clip.baked().at_speed(*speed).map_err(failed)?),
        BatchEdit::RootMotion { ground, vertical, turn } => {
            let clip = clip.baked_root();
            let has_motion = clip.frames.root_motion().is_some();
            has_motion.then(|| clip.with_scaled_root_motion(*ground, *vertical, *turn)).transpose().map_err(failed)?
        }
        BatchEdit::Paste { frame, layer } => {
            let layer = layer.trim();
            let target = match clip.layer_named(layer) {
                _ if layer.is_empty() => clip.clone(),
                Some(at) => clip.with_active_layer(at),
                None => clip.with_new_layer(layer),
            };
            let frame = (*frame).min(clip.frame_count() as i32 - 1);
            let Some(pasted) = cx.read(|project| paste_offsets(project, &target, frame))? else { return Ok(None) };
            for name in pasted.missing {
                if !skipped.contains(&name) {
                    skipped.push(name);
                }
            }
            // Its own is the active one again
            (!pasted.keys.is_empty()).then(|| pasted.clip.with_active_layer(clip.active_layer))
        }
        BatchEdit::LayerWeight { layer, weight } => {
            if !weight.is_finite() || *weight < 0.0 {
                return Err(AppError::invalid("A weight is a number from 0 on"));
            }
            clip.layer_named(layer.trim()).map(|at| clip.with_layer(at, |layer| layer.weight = *weight))
        }
    })
}
