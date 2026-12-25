//! What a clip needs in the other editors: an entry in the time act, and clip generators in the behavior.

use sb_contract::{Project, Registry, Result};
use sb_project::project_model::{behavior_registration_refusal, ProjectModel};
use serde::Serialize;
use ts_rs::TS;

use crate::bank::{opened, OfClip};

pub(super) fn register(r: &mut Registry) {
    r.query("animation/clip/links", links);
}

/// Where the page goes for a clip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "AnimationClipLinks")]
#[serde(rename_all = "camelCase")]
pub struct ClipLinks {
    pub register: String,
    /// Why the Behavior Editor can't add the clip.
    pub register_refusal: Option<String>,
    /// Null without an entry in the time act.
    pub time_act: Option<String>,
    /// How the clip gets one. Null when it has one, and when it isn't new.
    pub make_entry: Option<MakeEntry>,
    /// The time acts could be read.
    pub knows_time_acts: bool,
}

/// The entry of the clip that this one was made from is copied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MakeTimeActEntry")]
#[serde(rename_all = "camelCase")]
pub struct MakeEntry {
    pub link: String,
    pub template: String,
    pub template_has_entry: bool,
}

fn links(project: &Project, args: OfClip) -> Result<ClipLinks> {
    let open = opened(project)?;
    let (clip, character, acts) = (open.source(args.clip)?, &open.character, &open.time_acts);
    let (animation, set) = (clip.animation_id, &character.set);
    let refusal = behavior_registration_refusal(project.parts.get::<ProjectModel>()?, &character.name);
    let has_entry = acts.events(animation).is_some();
    let template = clip.template().filter(|_| !has_entry && clip.is_new());
    Ok(ClipLinks {
        register: format!("behavior/register/{}/{animation}", character.name),
        register_refusal: refusal.map(|key| character.format.words.format(key, &[&character.name.as_str()])),
        time_act: has_entry.then(|| format!("tae/select/{set}/{animation}")),
        make_entry: template.map(|template| MakeEntry {
            link: format!("tae/copyanim/{set}/{}/{animation}", template.animation_id),
            template: template.name.clone(),
            template_has_entry: acts.events(template.animation_id).is_some(),
        }),
        knows_time_acts: !acts.is_empty(),
    })
}
