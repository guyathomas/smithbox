//! Whether gravity is off while the root motion of a clip rises. Otherwise the game holds the character to the ground, and the clip
//! doesn't lift it: nearly all clips of the games that rise have an event that disables gravity.

use sb_clip::editable::EditableClip;
use sb_contract::ProjectType;
use sb_io::Vector3;
use sb_settings::settings::json;
use sb_settings::Localization;
use serde::Deserialize;

use super::time_acts::{definitions, read_types};
use super::TimeActs;

/// How far, in metres, the root has to rise to count.
const RISE: f32 = 0.15;
/// Clips of the games can lose a frame or two, so less than this part of the way up has to be without gravity.
const COVERED: f32 = 0.75;
/// In seconds, for frames at the very ends of an event.
const TOLERANCE: f32 = 1e-3;

/// The event that turns gravity off in a game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GravityCheck {
    /// The type of the event and the value of its first field. `None` when it isn't known for the game, and nothing is checked.
    pub flag: Option<(i32, i32)>,
}

/// How a clip rises.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rise {
    /// The first frame that is clearly above the start.
    pub first: usize,
    pub peak: usize,
    /// In metres.
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GravityProblem {
    NoTimeAct,
    /// Gravity is never off on the way up.
    NotDisabled,
    PartlyDisabled,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GravityResult {
    /// `None` for a clip that doesn't rise.
    pub rise: Option<Rise>,
    pub problem: Option<GravityProblem>,
}

/// The fields of an enum file that are used here.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", default)]
#[derive(Default)]
struct EnumFile {
    options: Vec<EnumOption>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct EnumOption {
    key: String,
    names: Vec<OptionName>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct OptionName {
    language: String,
    text: Option<String>,
}

impl GravityCheck {
    /// Finds the event whose first field is a FlagType, and the flag that disables gravity.
    pub fn of(game: ProjectType, words: &Localization) -> Self {
        let read = |root: roxmltree::Node| {
            let sets_flag = |action: &roxmltree::Node| {
                action.has_tag_name("action")
                    && action.first_element_child().and_then(|field| field.attribute("enum")) == Some("FlagType")
            };
            let Some(action) = root.children().find(sets_flag) else { return Ok(None) };
            let path = definitions(game).join("Enums/FlagType.json");
            if !path.is_file() {
                return Ok(None);
            }
            let flags: EnumFile = json::from_str(&json::decode(&std::fs::read(path)?))?;
            let is_gravity = |name: &OptionName| {
                let text = name.text.as_deref().unwrap_or_default();
                name.language == "English" && text.to_ascii_lowercase().contains("disable gravity")
            };
            let flag = flags.options.iter().find(|option| option.names.iter().any(is_gravity));
            let action = action.attribute("id").and_then(|id| id.trim().parse().ok());
            Ok(action.zip(flag.and_then(|flag| flag.key.trim().parse().ok())))
        };
        Self { flag: read_types(game, words, read).flatten() }
    }

    /// When gravity is off in an animation, in seconds. `None` without a time act.
    pub fn windows(&self, acts: &TimeActs, animation: i64) -> Option<Vec<[f32; 2]>> {
        let events = acts.events(animation)?.iter();
        let is_off = |event_type: i32, field: Option<i32>| {
            self.flag.is_some_and(|flag| Some(flag) == field.map(|f| (event_type, f)))
        };
        Some(events.filter(|e| is_off(e.event_type, e.first_field)).map(|e| [e.start, e.end]).collect())
    }

    /// Looks at a clip as it plays with its keys. Only the way up counts: clips of the games have gravity on again shortly before
    /// they land.
    pub fn check(&self, acts: &TimeActs, animation: i64, clip: &EditableClip) -> GravityResult {
        let rise = rise(clip).filter(|_| self.flag.is_some());
        let Some(Rise { first, peak, .. }) = rise else { return GravityResult { rise, problem: None } };
        let Some(windows) = self.windows(acts, animation) else {
            return GravityResult { rise, problem: Some(GravityProblem::NoTimeAct) };
        };
        let is_covered = |frame: &usize| {
            let time = *frame as f32 * clip.frame_duration;
            windows.iter().any(|[start, end]| time >= start - TOLERANCE && time <= end + TOLERANCE)
        };
        let covered = (first..=peak).filter(is_covered).count();
        let all = (first..=peak).count();
        let problem = match covered {
            0 => Some(GravityProblem::NotDisabled),
            _ if (covered as f32) < COVERED * all as f32 => Some(GravityProblem::PartlyDisabled),
            _ => None,
        };
        GravityResult { rise, problem }
    }
}

/// How far the root is above where it started, frame by frame.
fn heights(clip: &EditableClip) -> Vec<f32> {
    let Some(motion) = clip.effective_root_motion().filter(|motion| motion.len() > 1) else { return Vec::new() };
    let up = clip.up_axis();
    let height = |sample: &sb_io::Vector4| Vector3 { x: sample.x, y: sample.y, z: sample.z }.dot(up);
    let start = height(&motion[0]);
    motion.iter().map(|sample| height(sample) - start).collect()
}

fn rise(clip: &EditableClip) -> Option<Rise> {
    let heights = heights(clip);
    let first = heights.iter().position(|height| *height > RISE)?;
    let mut rise = Rise { first, peak: 0, height: 0.0 };
    for (frame, height) in heights.into_iter().enumerate() {
        if height > rise.height {
            (rise.peak, rise.height) = (frame, height);
        }
    }
    Some(rise)
}

/// The last frame for an event that disables gravity from the first one on, as in the games: the last one that is clearly above
/// the start. `None` for a clip that doesn't rise.
pub fn suggested_window(clip: &EditableClip) -> Option<usize> {
    heights(clip).iter().rposition(|height| *height > RISE)
}
