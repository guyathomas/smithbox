//! Retargets clips of the source in use to the open character.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use sb_clip::editable::{
    auto_map, auto_scale, master_bones, retarget, untracked_matches, EditableClip, RetargetMap, RetargetMatch,
    RetargetSettings,
};
use sb_contract::{AppError, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_resources::animation_data::{BlendMode, SkeletonData};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{Preset, RetargetCharacter, RetargetSources};
use crate::bank::{opened, put_clips, readable_clip, select_clip, OpenCharacter, PutInto};
use crate::names::{animation_id, animation_name, category_size};

pub(super) fn register(r: &mut Registry) {
    r.task("animation/retarget/map", map);
    r.task("animation/retarget/run", |cx, args: RunArgs| run(&cx, args));
}

/// What becomes of the bones with a preset. The source is the character that was opened last.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfRetargetMap")]
struct OfMap {
    preset: Preset,
    /// A clip of the open character, whose tracks the result gets.
    template: Option<u32>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "RetargetMap")]
pub(crate) struct MapInfo {
    /// The bones of the open character.
    bones: Vec<MappedBone>,
    /// The scale that fits the skeletons.
    scale: f32,
    template: Option<Template>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "RetargetBone")]
pub(crate) struct MappedBone {
    name: String,
    /// How many bones are above it.
    depth: usize,
    /// Its pair, by its place in the source's skeleton.
    source: Option<usize>,
    kind: MatchKind,
}

/// How a bone got its pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "RetargetMatch")]
pub(crate) enum MatchKind {
    None,
    Exact,
    Name,
    Mirror,
    Manual,
}

impl From<RetargetMatch> for MatchKind {
    fn from(kind: RetargetMatch) -> Self {
        match kind {
            RetargetMatch::None => Self::None,
            RetargetMatch::Exact => Self::Exact,
            RetargetMatch::Name => Self::Name,
            RetargetMatch::Mirror => Self::Mirror,
            RetargetMatch::Manual => Self::Manual,
        }
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "RetargetTemplate")]
pub(crate) struct Template {
    tracks: usize,
    /// The bones that carry all others.
    masters: Vec<String>,
    /// Those with a pair that the template has no track for.
    untracked: Vec<String>,
}

fn source(cx: &TaskContext) -> Result<Arc<RetargetCharacter>> {
    let source = cx.read(|project| Ok(project.parts.get::<RetargetSources>().ok().and_then(|of| of.character.clone())));
    source?.ok_or_else(|| AppError::not_found("No character is open to take clips from"))
}

/// Which bone each follows, and the scale that fits the skeletons.
pub(crate) fn mapped(source: &SkeletonData, target: &SkeletonData, preset: &Preset) -> (RetargetMap, f32) {
    let manual: HashMap<_, _> = preset.bones.iter().map(|(to, from)| (to.clone(), from.clone())).collect();
    let map = auto_map(source, target, &manual);
    let scale = auto_scale(source, target, &map);
    (map, scale)
}

/// The clip whose tracks are used: as the file has it, which only a new one isn't in.
fn template_clip(cx: &TaskContext, id: u32) -> Result<Arc<EditableClip>> {
    let (character, clip) = cx.read(|project| {
        let open = opened(project)?;
        Ok((open.character.clone(), open.source(id)?.clone()))
    })?;
    match clip.is_new() {
        true => readable_clip(cx, id),
        false => character.saved_clip(&clip).map_or_else(|| readable_clip(cx, id), Ok),
    }
}

fn map(cx: TaskContext, args: OfMap) -> Result<MapInfo> {
    let source = source(&cx)?;
    let character = cx.read(|project| Ok(opened(project)?.character.clone()))?;
    let target = character.skeleton();
    let (map, scale) = mapped(source.character.skeleton(), target, &args.preset);
    let names = |bones: Vec<usize>| bones.into_iter().map(|bone| target.bones[bone].name.to_string()).collect();
    let template = match args.template {
        Some(clip) => {
            let clip = template_clip(&cx, clip)?;
            Some(Template {
                tracks: clip.track_count(),
                masters: names(master_bones(&clip, target)),
                untracked: names(untracked_matches(&map, &clip)),
            })
        }
        None => None,
    };
    Ok(map_info(&map, scale, target, template))
}

pub(crate) fn map_info(map: &RetargetMap, scale: f32, target: &SkeletonData, template: Option<Template>) -> MapInfo {
    let mut depths: Vec<usize> = Vec::with_capacity(target.bones.len());
    for bone in &target.bones {
        // A parent comes before its children
        let above = bone.parent.and_then(|parent| depths.get(parent));
        depths.push(above.map_or(0, |depth| depth + 1));
    }
    let bones = target.bones.iter().enumerate().map(|(index, bone)| MappedBone {
        name: bone.name.to_string(),
        depth: depths[index],
        source: map.sources[index],
        kind: map.kinds[index].into(),
    });
    MapInfo { bones: bones.collect(), scale, template }
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "RunRetarget")]
struct RunArgs {
    /// Clips of the source.
    clips: Vec<u32>,
    preset: Preset,
    into: Into,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "RetargetInto")]
#[serde(tag = "kind")]
enum Into {
    /// The one source clip becomes the content of a clip, and gets the tracks that this has.
    Clip { clip: u32 },
    /// Each gets the ID that it has in the source.
    SourceId {
        /// Whose tracks new clips get, unless it is of another category than they.
        template: u32,
        existing: Existing,
    },
}

/// What happens when the ID is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "RetargetExisting")]
enum Existing {
    Replace,
    Skip,
    /// It gets the next free ID of the category.
    NextFree,
}

struct Job {
    source: u32,
    into: PutInto,
    template: u32,
}

/// What is to be made, and the names of the clips that aren't.
fn jobs(open: &OpenCharacter, source: &RetargetCharacter, args: &RunArgs) -> Result<(Vec<Job>, Vec<String>)> {
    let picked: BTreeSet<_> = args.clips.iter().copied().collect();
    let clips = source.clips.iter().filter(|clip| picked.contains(&clip.id));
    let (template, existing) = match args.into {
        Into::Clip { clip } => {
            open.source(clip)?;
            let jobs: Vec<_> =
                clips.map(|from| Job { source: from.id, into: PutInto::Clip(clip), template: clip }).collect();
            if jobs.len() != 1 {
                let words = &open.character.format.words;
                return Err(AppError::invalid(words.format("ANIM_Retarget_Into_Pick_One", &[&jobs.len()])));
            }
            return Ok((jobs, Vec::new()));
        }
        Into::SourceId { template, existing } => (open.source(template)?, existing),
    };
    let game = open.character.game();
    let category = |id: i64| id.div_euclid(category_size(game));
    let template_for = |id: i64| {
        let same = |clip: &i64| category(*clip) == category(id);
        if same(&template.animation_id) {
            return template.id;
        }
        let other = open.clips().iter().find(|clip| !clip.is_new() && same(&clip.animation_id));
        other.map_or(template.id, |clip| clip.id)
    };
    let mut taken: BTreeSet<i64> = open.clips().iter().map(|clip| clip.animation_id).collect();
    let (mut jobs, mut passed) = (Vec::new(), Vec::new());
    for from in clips {
        let Some(mut id) = animation_id(game, &from.name) else {
            passed.push(from.name.clone());
            continue;
        };
        let used = open.clips().iter().find(|clip| clip.animation_id == id);
        if let Some(used) = used {
            match existing {
                Existing::Replace => {
                    jobs.push(Job { source: from.id, into: PutInto::Clip(used.id), template: used.id });
                    continue;
                }
                Existing::Skip => {
                    passed.push(from.name.clone());
                    continue;
                }
                Existing::NextFree => {}
            }
        }
        // Also for one that another clip of this step has taken
        if taken.contains(&id) {
            let next = (id + 1..).take_while(|next| category(*next) == category(id)).find(|next| !taken.contains(next));
            let Some(next) = next else {
                passed.push(from.name.clone());
                continue;
            };
            id = next;
        }
        taken.insert(id);
        let template = template_for(id);
        jobs.push(Job { source: from.id, into: PutInto::New { template, name: animation_name(game, id) }, template });
    }
    Ok((jobs, passed))
}

fn run(cx: &TaskContext, args: RunArgs) -> Result<()> {
    let source = source(cx)?;
    let (character, doc, (jobs, passed)) = cx.read(|project| {
        let open = opened(project)?;
        Ok((open.character.clone(), open.doc, jobs(open, &source, &args)?))
    })?;
    let words = character.format.words.clone();
    if !passed.is_empty() {
        let names = passed.iter().take(20).cloned().collect::<Vec<_>>().join(", ");
        tracing::info!("{}", words.format("ANIM_Retarget_Passed", &[&passed.len(), &names]));
    }
    if jobs.is_empty() {
        return Ok(());
    }

    let from = source.character.skeleton();
    let (map, auto) = mapped(from, character.skeleton(), &args.preset);
    let settings = RetargetSettings {
        scale: args.preset.scale.unwrap_or(auto),
        root_motion: args.preset.root_motion,
        master_offset: args.preset.offset(),
        level_first_frame: args.preset.level_first_frame,
    };
    let count = jobs.len();
    let mut templates: BTreeMap<u32, Arc<EditableClip>> = BTreeMap::new();
    let mut results = Vec::new();
    for (at, job) in jobs.into_iter().enumerate() {
        cx.progress(at, count)?;
        cx.message(words.format("ANIM_Retarget_Running", &[&at, &count]));
        let clip = source.clips.iter().find(|clip| clip.id == job.source);
        let Some(clip) = clip else { continue };
        let mut made = || -> Result<EditableClip> {
            let template = match templates.get(&job.template) {
                Some(template) => template.clone(),
                None => templates.entry(job.template).or_insert(template_clip(cx, job.template)?).clone(),
            };
            let unreadable = || AppError::unsupported(words.get("ANIM_Retarget_Unreadable"));
            let own = source.character.saved_clip(clip).ok_or_else(unreadable)?;
            if own.blend_mode != BlendMode::Normal {
                return Err(AppError::unsupported(words.get("ANIM_Retarget_Additive")));
            }
            retarget(&own, from, character.skeleton(), &map, &template, &settings)
                .map_err(|error| AppError::invalid(error.to_string()))
        };
        match made() {
            Ok(made) => results.push((job.into, made)),
            Err(error) => tracing::error!("{}", words.format("ANIM_Op_Failed", &[&clip.name, &error.message])),
        }
    }

    let done = results.len();
    let name = &source.character.name;
    cx.edit(|project| {
        project.take_back()?;
        // They were made for that one
        if opened(project).map(|open| open.doc).ok() != Some(doc) {
            return Err(AppError::conflict(words.get("ANIM_Retarget_Character_Changed")));
        }
        if results.is_empty() {
            return Ok(());
        }
        let ids = put_clips(project, results, words.format("ANIM_Action_Retarget", &[&done, name]))?;
        select_clip(project, ids.first().copied())
    })?;
    let failed = count - done;
    tracing::info!("{}", words.format("ANIM_Retarget_Done", &[&done, &failed, name, &character.name]));
    Ok(())
}
