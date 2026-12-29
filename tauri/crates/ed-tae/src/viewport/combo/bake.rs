//! Bake from the same clips and state-info gates as playback. Work on
//! snapshots while reading binders, sampling motion and compressing the
//! result. Only after revalidation publish both edits as one undo step.
use super::super::Key;
use super::{
    clip::{self, Segment},
    scene, ComboId, Step,
};
use crate::{
    playback::{Request, Resolved},
    tae_data::{Animation, PendingAnimationFile, TimeActAssets},
    tae_edit::{
        actions::{described, AddAnimations, AnimationPlace, ImportAnimationFile},
        history, info, words,
    },
    ui::{animations::file_name, files::Files},
};
use sb_contract::{Action, AppError, Project, Result, TaskContext};
use sb_edit::{Compound, Edit};
use sb_project::project_model::{containers_game, read_options, ProjectModel};
use sb_resources::animation_data::{AnimationPackage, AnimationReader, BlendMode};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};
use ts_rs::TS;

#[derive(Deserialize, TS)]
pub(super) struct ComboBake {
    id: ComboId,
    number: String,
    replace: Option<u32>,
}

#[derive(Serialize, TS)]
#[serde(tag = "kind")]
pub(super) enum BakedCombo {
    Replace { name: String, version: u32 },
    Added { animation: u32 },
}

struct Target {
    version: u32,
    entry: u32,
    number: i64,
    full: i64,
    name: String,
    file: String,
}
impl ComboBake {
    fn target(&self, p: &Project) -> Result<Target> {
        let (view, source) = self.id.get(p)?;
        let step = view.combos.steps(source.uid).first().ok_or_else(super::changed)?;
        let (entry, animation) = source.find_animation(step.animation).ok_or_else(|| {
            AppError::not_found(words(
                p,
                "TAE_ComboBuilder_Bake_Animation_Missing",
                &[&1, &source.rules.animation_name(step.animation)],
            ))
        })?;
        let time_act = entry.time_act.as_ref().ok_or_else(super::changed)?;
        let number = self.number.trim().parse::<i64>().ok().filter(|&n| n >= 0).ok_or_else(|| {
            let field = words(p, "TAE_PropertiesWindow_Animation_ID", &[]);
            AppError::invalid(words(p, "TAE_PropertiesWindow_TimeAct_Invalid_Value", &[&self.number, &field]))
        })?;
        if time_act.animations.iter().any(|a| a.data.id == number) {
            return Err(AppError::conflict(words(p, "TAE_PropertiesWindow_Animation_ID_In_Use", &[&number])));
        }
        let full = source.rules.full_id(entry.file.category, number);
        // A full TAE id is wider than the corresponding HKX binder key.
        // Never silently wrap and overwrite a different animation.
        let key = source.rules.animation_file_id(full);
        if source.rules.animation_of_file(key, "a.hkx") != Some(full) {
            let field = words(p, "TAE_PropertiesWindow_Animation_ID", &[]);
            return Err(AppError::invalid(words(
                p,
                "TAE_PropertiesWindow_TimeAct_Invalid_Value",
                &[&self.number, &field],
            )));
        }
        let version = source.open().ok_or_else(super::changed)?.animation_files_version();
        if self.replace.is_some_and(|v| v != version) {
            return Err(super::changed());
        }
        let name = source.rules.animation_name(full);
        let file = file_name(source, entry, animation, number, "");
        Ok(Target { version, entry: entry.uid, number, full, name, file })
    }
}
pub(super) fn name(p: &Project, args: ComboBake) -> Result<String> {
    Ok(args.target(p)?.name)
}

struct Input {
    step: Step,
    animation: Arc<Animation>,
    request: Request,
}

struct Playback {
    key: Key,
    package: Arc<AnimationPackage>,
    disabled: Option<HashSet<i32>>,
    blending: bool,
}
impl Playback {
    fn of(p: &Project, id: ComboId) -> Result<Self> {
        id.get(p)?;
        let scene = scene(p, id.view)?;
        let key = Key::of(p, id.view, &scene.choices.lock())?;
        let state = scene.state.lock();
        if state.combo.is_some() {
            return Err(AppError::refused("Stop the combo before baking"));
        }
        let current = state.current.as_ref().filter(|s| s.key == key).ok_or_else(super::changed)?;
        let package = current
            .subject
            .as_ref()
            .and_then(|s| s.package.clone())
            .ok_or_else(|| AppError::not_found(words(p, "TAE_ComboBuilder_Bake_No_Model", &[])))?;
        let settings = p.shared.get::<Settings>();
        let opts = &settings.time_act_editor;
        let disabled = opts.TimeActEditor_Sim_State_Info.then(|| state.clock.disabled.clone());
        Ok(Self { key, package, disabled, blending: opts.TimeActEditor_Sim_Blending })
    }
    fn check(&self, p: &Project, id: ComboId) -> Result<()> {
        let actual = Self::of(p, id)?;
        if self.key != actual.key
            || !Arc::ptr_eq(&self.package, &actual.package)
            || self.disabled != actual.disabled
            || self.blending != actual.blending
        {
            return Err(super::changed());
        }
        Ok(())
    }
}

struct Snapshot {
    playback: Playback,
    reader: AnimationReader,
    inputs: Vec<Input>,
    early: bool,
    files: Files,
    target: Target,
}
impl Snapshot {
    fn of(p: &Project, args: &ComboBake) -> Result<Self> {
        let id = args.id;
        let target = args.target(p)?;
        let playback = Playback::of(p, id)?;
        let (view, source) = id.get(p)?;
        let files = Files::of(p, source)?;
        let def = p.parts.get::<TimeActAssets>().ok().and_then(|a| a.def(&source.name)).map(Arc::as_ref);
        let mut inputs = vec![];
        for (i, step) in view.combos.steps(id.source).iter().enumerate() {
            let (entry, animation) = source.find_animation(step.animation).ok_or_else(|| {
                AppError::not_found(words(
                    p,
                    "TAE_ComboBuilder_Bake_Animation_Missing",
                    &[&(i + 1), &source.rules.animation_name(step.animation)],
                ))
            })?;
            let request = Request::new(source, entry, animation, def);
            inputs.push(Input { step: step.clone(), animation: animation.clone(), request });
        }
        let game = p.parts.get::<ProjectModel>()?.descriptor.project_type;
        let reader = AnimationReader::new(game, read_options(containers_game(game)?, &p.shared.get::<Settings>()))?;
        Ok(Self { playback, reader, inputs, early: view.combos.early, files, target })
    }
}

fn document(
    reader: &AnimationReader,
    package: &AnimationPackage,
    selected: &Resolved,
) -> Result<sb_havok::HavokDocument> {
    let types = selected.index.and_then(|i| package.compendium(i));
    if let Some(pending) = &selected.pending {
        let types = types.or_else(|| (0..package.animations().len()).find_map(|i| package.compendium(i)));
        return Ok(reader.document(&pending.bytes, types)?);
    }
    let index = selected.index.ok_or_else(super::changed)?;
    Ok(reader.document(&package.file(index)?, types)?)
}

pub(super) fn bake(cx: TaskContext, args: ComboBake) -> Result<BakedCombo> {
    let Snapshot { playback, reader, inputs, early, files, target } = cx.read(|p| Snapshot::of(p, &args))?;
    let id = args.id;
    let package = &playback.package;
    let mut base = None;
    let mut steps = Vec::with_capacity(inputs.len());
    for (i, input) in inputs.into_iter().enumerate() {
        cx.check()?;
        let failed = |key: &str| cx.read(|p| Ok(AppError::refused(words(p, key, &[&(i + 1), &input.request.name]))));
        let Some(primary) = input.request.primary(package, &reader)? else {
            return Err(failed("TAE_ComboBuilder_Bake_Clip_Missing")?);
        };
        if primary.clip.blend_mode != BlendMode::Normal {
            return Err(failed("TAE_ComboBuilder_Bake_Additive")?);
        }
        if i == 0 {
            base = Some(document(&reader, package, &primary)?)
        }
        let clip = primary.clip;
        let events = &input.request.events;
        let (start, end) =
            input.step.timing(events, clip.frame_duration, clip.duration, playback.disabled.as_ref(), early).span;
        let blend = if i > 0 && playback.blending { events.blend_duration() } else { 0. };
        steps.push(Segment { animation: input.animation.to_file(), clip, start, end, blend });
    }
    let base = base.ok_or_else(super::changed)?;
    cx.check()?;
    let files = files.open(false)?;
    if files.is_of_character() && files.is_empty() {
        return Err(cx.read(|p| {
            let (_, source) = id.get(p)?;
            Ok(AppError::refused(words(p, "TAE_AnimationWindow_Import_Shared_Set", &[&source.name])))
        })?);
    }
    if files.contains(target.full) && args.replace.is_none() {
        return Ok(BakedCombo::Replace { name: target.name, version: target.version });
    }
    let binders = files.home_of(target.full);
    let reviewed = files.review_clip(target.full, &binders)?;
    let paths = binders.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
    drop(files);
    let baked = clip::encode(base, package.skeleton(), &steps)?;
    let format = format!("{:?}", baked.written.format);
    let file = Arc::new(PendingAnimationFile { id: target.full, binders, bytes: baked.bytes, reviewed });
    let animation = clip::animation(target.number, target.file, &steps);
    let count = steps.len();
    cx.check()?;
    cx.edit(|p| {
        playback.check(p, id)?;
        let import = ImportAnimationFile::new(p, id.view, id.source, file)?;
        let add = AddAnimations::new(p, id.view, target.entry, animation, AnimationPlace::ById)?;
        let uid = add.animations()[0];
        let actions: Vec<Box<dyn Action>> = vec![Box::new(import), Box::new(add)];
        let name = words(p, "TAE_History_Bake_Combo", &[&target.name, &count]);
        let action = Compound::new(described(p, name, [id.source, target.entry]), actions);
        p.take_back()?;
        playback.check(p, id)?;
        p.execute(history(id.view), Box::new(action))?;
        info(p, "TAE_ComboBuilder_Bake_Done", &[&count, &target.name, &baked.frames, &format, &paths]);
        if !baked.has_root {
            info(p, "TAE_ComboBuilder_Bake_No_Root_Motion", &[])
        }
        Ok(BakedCombo::Added { animation: uid })
    })
}
