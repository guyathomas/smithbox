//! Rewrite each binder once. Clip fallback always uses the *unscaled*
//! skeleton. Split animation binders inherit that skeleton from the base.
use super::{
    clips,
    havok::Group,
    media::{self, Distances},
    params,
    plan::{member, Active, File, Kind, Plan},
};
use crate::model_core::{ModelBinder, ModelFiles};
use sb_assets::flver::flver2::Flver2;
use sb_containers::{unwrap_dcx, BinderFile, Bnd4, DcxType};
use sb_contract::{AppError, Result, TaskContext};
use sb_havok::HavokCompendium;
use sb_io::SoulsFile;
use sb_project::{
    project_model::{compress_for_save, save_compression},
    vfs::VfsPath,
};
use sb_resources::animation_data::{skeleton_id, SkeletonData, COMPENDIUM_ID};
use sb_scripts::tae::Tae;
use serde::Serialize;
use std::{collections::BTreeMap, sync::Arc};
use ts_rs::TS;

#[derive(Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CharacterScaleResult {
    pub character: String,
    pub written: Vec<String>,
    pub models: usize,
    pub vertices: usize,
    pub skeleton_bones: usize,
    pub clips: usize,
    pub exact: usize,
    pub worst_clip: Option<String>,
    pub worst_error_ratio: f64,
    pub behavior_files: usize,
    pub behavior_values: usize,
    pub physics_files: usize,
    pub physics_values: usize,
    pub cloth_files: usize,
    pub cloth_values: usize,
    pub time_act_files: usize,
    pub time_act_values: usize,
    pub warnings: Vec<String>,
    pub params: params::Stats,
    pub params_changed: bool,
    pub copy_container: Option<u32>,
}

#[derive(Default)]
pub struct Stage {
    pub data: BTreeMap<VfsPath, Vec<u8>>,
    pub replacement: Option<ModelFiles>,
    pub result: CharacterScaleResult,
}

fn pack(active: &Active, plain: Vec<u8>, compression: DcxType) -> Result<Vec<u8>> {
    let compression = save_compression(active.source.game(), &active.source.settings, compression);
    compress_for_save(plain, compression, &active.source.text)
}

struct Conversion<'a> {
    plan: &'a Plan,
    stage: Stage,
    distances: Distances,
    skeleton: Option<SkeletonData>,
    completed: usize,
    total: usize,
}

impl Conversion<'_> {
    fn one(
        &mut self,
        f: &File,
        entry: &mut BinderFile,
        types: Option<&Arc<HavokCompendium>>,
        skeleton: bool,
    ) -> Result<bool> {
        let active = &self.plan.active;
        let request = &self.plan.request;
        let summary = &mut self.stage.result;
        let scale = request.scale;
        if let (Some(rename), Some(name)) = (&f.rename, &mut entry.name) {
            *name = rename.text(name);
        }
        let name = entry.name.as_deref().unwrap_or_default();
        let member = member(active.source.game(), f.kind, entry.id, name);
        let model = member.model && request.models;
        let time = member.time_act
            && (request.time_acts && matches!(f.kind, Kind::Animations | Kind::Behavior) || f.rename.is_some());
        let clip = member.clip && request.clips;
        let physics = member.physics && request.ragdoll;
        let cloth = member.cloth && request.cloth;
        let behavior = member.behavior && request.behavior;
        let names = member.project && f.rename.is_some();
        if !(model || time || clip || physics || cloth || behavior || names || skeleton) {
            return Ok(false);
        }
        let (raw, dcx) = unwrap_dcx(&entry.bytes, &active.reading.options())?;
        let plain = if model {
            let mut flver = Flver2::from_bytes(&raw)?;
            summary.vertices += media::model(&mut flver, scale);
            let bytes = flver.to_bytes()?;
            let back = Flver2::from_bytes(&bytes)?;
            if back.meshes.len() != flver.meshes.len() || back.nodes.len() != flver.nodes.len() {
                return Err(AppError::invalid(format!("The model changed shape during readback of {name}.")));
            }
            summary.models += 1;
            bytes
        } else if time {
            let mut tae = Tae::from_bytes(&raw)?;
            if let Some(rename) = &f.rename {
                rename.time_act(&mut tae)?;
            }
            if request.time_acts && matches!(f.kind, Kind::Animations | Kind::Behavior) {
                let n = media::time_act(&mut tae, &self.distances, scale);
                if n != 0 {
                    summary.time_act_files += 1;
                    summary.time_act_values += n;
                } else if f.rename.is_none() {
                    return Ok(false);
                }
            }
            let bytes = tae.to_bytes()?;
            Tae::from_bytes(&bytes)?;
            bytes
        } else if clip {
            let Some(skeleton) = self.skeleton.as_ref() else {
                return Err(AppError::invalid((active.source.text)("CHRSCALE_Fail_No_Skeleton", &[f.path.as_str()])));
            };
            let scaled = match clips::convert(&active.animation, &raw, types, skeleton, scale) {
                Ok(scaled) => scaled,
                Err(e) => {
                    summary
                        .warnings
                        .push(format!("{} {e}", (active.source.text)("CHRSCALE_Fail_Clip_Decode", &[name])));
                    return Ok(false);
                }
            };
            active.animation.document(&scaled.data, types)?;
            if let Some(ratio) = scaled.error_ratio {
                if ratio.is_finite() && ratio > summary.worst_error_ratio {
                    summary.worst_clip = Some(name.to_string());
                    summary.worst_error_ratio = ratio;
                }
            } else {
                summary.exact += 1;
            }
            summary.clips += 1;
            scaled.data
        } else {
            let mut doc = match active.animation.document(&raw, types) {
                Ok(doc) => doc,
                Err(e) if (behavior || names) && !physics && !cloth && !skeleton => {
                    summary.warnings.push(format!("{name} was left unchanged. {e}"));
                    return Ok(false);
                }
                Err(e) => return Err(e.into()),
            };
            let mut changed = false;
            if let Some(rename) = f.rename.as_ref().filter(|_| names) {
                changed |= rename.graph(&mut doc.objects) > 0;
            }
            if skeleton {
                summary.skeleton_bones += Group::Skeleton.apply(&mut doc.objects, scale);
                changed = true;
            }
            for (enabled, group, files, values) in [
                (
                    physics,
                    Group::Physics { scale_mass: request.scale_mass },
                    &mut summary.physics_files,
                    &mut summary.physics_values,
                ),
                (cloth, Group::Cloth, &mut summary.cloth_files, &mut summary.cloth_values),
                (behavior, Group::Behavior, &mut summary.behavior_files, &mut summary.behavior_values),
            ] {
                if enabled {
                    let n = group.apply(&mut doc.objects, scale);
                    if n > 0 {
                        *files += 1;
                        *values += n;
                        changed = true;
                    }
                }
            }
            if !changed {
                return Ok(false);
            }
            let bytes = doc.write()?;
            active.animation.document(&bytes, types)?;
            bytes
        };
        entry.bytes = pack(active, plain, dcx)?;
        Ok(true)
    }

    fn binder(&mut self, cx: &TaskContext, f: &File, data: &[u8]) -> Result<Option<Vec<u8>>> {
        let active = &self.plan.active;
        let request = &self.plan.request;
        let (mut binder, compression) = active.reading.file::<Bnd4>(data)?;
        let types = binder
            .files
            .iter()
            .find(|entry| {
                entry.id == COMPENDIUM_ID
                    || entry.name.as_deref().is_some_and(|n| n.to_ascii_lowercase().ends_with(".compendium"))
            })
            .map(|e| active.animation.compendium(&e.bytes))
            .transpose()?;
        let skeleton = skeleton_id(binder.files.iter().map(|e| e.id));
        let skeleton_at =
            (f.kind == Kind::Animations).then(|| binder.files.iter().position(|e| e.id == skeleton)).flatten();
        if let Some(i) = skeleton_at {
            if request.clips && self.skeleton.is_none() {
                self.skeleton = active.animation.skeleton(&binder.files[i].bytes, types.as_ref())?;
            }
        }
        let mut changed = f.rename.is_some();
        for (i, entry) in binder.files.iter_mut().enumerate() {
            cx.check()?;
            changed |= self.one(f, entry, types.as_ref(), request.skeleton && skeleton_at == Some(i))?;
            let item = member(active.source.game(), f.kind, entry.id, entry.name.as_deref().unwrap_or_default());
            if item.clip && request.clips || item.model && request.models {
                self.completed += 1;
                cx.progress(self.completed, self.total)?;
            }
        }
        if !changed {
            return Ok(None);
        }
        let bytes = pack(active, binder.to_bytes()?, compression)?;
        let (back, compression) = active.reading.file::<Bnd4>(&bytes)?;
        if back.files.len() != binder.files.len()
            || back.files.iter().zip(&binder.files).any(|(a, b)| a.id != b.id || a.name != b.name || a.bytes != b.bytes)
        {
            return Err(AppError::invalid(format!("The contents of {} changed during readback.", f.target)));
        }
        if f.kind == Kind::Models && f.rename.is_none() {
            let converted = ModelBinder::character(back, compression);
            self.stage.replacement = Some(active.source.model_from_binder(&active.model, &active.name, &converted)?);
        }
        Ok(Some(bytes))
    }
}

pub fn build(cx: &TaskContext, plan: &Plan) -> Result<Stage> {
    let request = &plan.request;
    let count = &plan.preview.contents;
    let distances = if request.time_acts && count.time_acts > 0 {
        media::distances(plan.active.source.game())?
    } else {
        Distances::default()
    };
    let mut job = Conversion {
        plan,
        stage: Stage::default(),
        distances,
        skeleton: None,
        completed: 0,
        total: 1
            + plan.files.len()
            + usize::from(request.clips) * count.clips
            + usize::from(request.models) * count.models,
    };
    job.stage.result.character.clone_from(&plan.preview.character);
    job.stage.result.params = plan.params.stats.clone();
    job.stage.result.params_changed = !plan.params.rows.is_empty();
    for f in &plan.files {
        cx.check()?;
        cx.message(format!("Converting {}", f.target));
        let data = f.read(&plan.active.source.model.files)?;
        let converted = if !f.needed(request) {
            let active = &plan.active;
            let (model, compression) = active.reading.file::<Bnd4>(&data)?;
            let unmodified = ModelBinder::character(model, compression);
            job.stage.replacement = Some(active.source.model_from_binder(&active.model, &active.name, &unmodified)?);
            None
        } else {
            match f.kind {
                Kind::Script => Some(data.to_vec()),
                Kind::Sound => {
                    let mut copy = data.to_vec();
                    if let Some(rename) = &f.rename {
                        rename.sound(f.path.as_str(), &mut copy);
                    }
                    Some(copy)
                }
                _ => job.binder(cx, f, &data)?,
            }
        };
        if let Some(bytes) = converted {
            job.stage.data.insert(f.target.clone(), bytes);
            job.stage.result.written.push(f.target.to_string());
        }
        job.completed += 1;
        cx.progress(job.completed, job.total)?;
    }
    if job.stage.data.is_empty() {
        job.stage.replacement = None;
    }
    Ok(job.stage)
}
