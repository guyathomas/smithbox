//! What could be wrong with the clips that an export writes (`AnimationExportCheck.cs`): what can be told without encoding them.

use sb_contract::{Registry, Result, TaskContext};
use serde::Serialize;
use ts_rs::TS;

use super::retime::pending;
use crate::bank::{clip, opened};
use crate::checks::{GravityCheck, GravityProblem};

pub(super) fn register(r: &mut Registry) {
    r.task("animation/export/check", |cx, (): ()| check(&cx));
}

/// A clip with something that the user should know before it is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "AnimationExportWarning")]
pub struct ExportWarning {
    pub clip: u32,
    pub name: String,
    pub warnings: Vec<String>,
}

fn check(cx: &TaskContext) -> Result<Vec<ExportWarning>> {
    let (character, acts, gravity, clips) = cx.read(|project| {
        let open = opened(project)?;
        let clips = open.clips().iter().filter(|clip| open.state(clip.id).is_unexported);
        let clips: Vec<_> = clips.map(|clip| (clip.clone(), pending(project, open, clip.id).is_some())).collect();
        Ok((open.character.clone(), open.time_acts.clone(), open.gravity, clips))
    })?;
    let words = &character.format.words;
    let mut found = Vec::new();
    let count = clips.len();
    for (index, (source, is_retimed)) in clips.into_iter().enumerate() {
        cx.progress(index, count)?;
        let Some(clip) = clip(cx, source.id)? else { continue };
        let mut warnings = Vec::new();
        let result = GravityCheck::check(&gravity, &acts, source.animation_id, &clip);
        let key = match result.problem {
            Some(GravityProblem::NotDisabled) => Some("ANIM_Export_Check_Gravity"),
            Some(GravityProblem::PartlyDisabled) => Some("ANIM_Export_Check_Gravity_Partly"),
            Some(GravityProblem::NoTimeAct) | None => None,
        };
        if let Some((key, rise)) = key.zip(result.rise) {
            warnings.push(words.format(key, &[&rise.first, &rise.peak]));
        }
        let events = acts.events(source.animation_id);
        if let Some(events) = events.filter(|_| clip.frame_duration > 0.0) {
            let last = clip.frame_count() - 1;
            let past = events.iter().filter(|event| event.start / clip.frame_duration > last as f32 + 0.5).count();
            if past > 0 {
                warnings.push(words.format("ANIM_Export_Check_Events_Past_End", &[&past, &last]));
            }
        }
        if is_retimed {
            warnings.push(words.get("ANIM_Export_Check_Retime_Pending").to_owned());
        }
        if source.is_new() && events.is_none() {
            warnings.push(words.get("ANIM_Export_Check_No_Time_Act").to_owned());
        }
        if !warnings.is_empty() {
            found.push(ExportWarning { clip: source.id, name: source.name.clone(), warnings });
        }
    }
    Ok(found)
}
