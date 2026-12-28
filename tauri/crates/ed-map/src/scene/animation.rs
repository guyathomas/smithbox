//! MapAnimationTool: a selected model can be played independently, or the map's idle poses can be
//! queued once the meshes have loaded. All changes are confined to the scene's instance data.
use std::collections::HashSet;
use std::sync::Arc;

use ed_preview::animation::{Binding, Source, Target};
use sb_contract::{DocId, ErrorCode, ProjectType, Result, TaskContext};
use sb_fields::{Object as Fields, Value};
use sb_maps::meta::MapData;
use sb_render::editor;
use sb_render::mesh_proxies::MeshProxy;
use sb_render::presenter::ViewportId;
use sb_render::resources::Container;
use sb_resources::animation_data::{is_supported_game, ModelKind};
use sb_viewport::ObjectKind;
use serde::Deserialize;
use ts_rs::TS;

use super::assets::Sources;
use super::groups::field;
use super::snapshot::Object;
use super::Scene;

pub(super) fn target(scene: &Scene, item: &Object, sources: &Sources, mesh: &Arc<MeshProxy>) -> Option<Arc<Target>> {
    let name = item.model.as_ref()?;
    let kind = match item.kind {
        ObjectKind::Enemy | ObjectKind::Player => ModelKind::Character,
        ObjectKind::Asset => ModelKind::Asset,
        _ => return None,
    };
    let (index, file) = sources.assets.iter().enumerate().find_map(|(index, asset)| {
        let (source, _) = asset.loaded_model(scene)?;
        let Container::Project(file) = &source.container else { return None };
        Some((index, file.clone()))
    })?;
    let source = Source::new(name, kind, file);
    Some(Arc::new(Target::new(source, vec![Binding::new(mesh, index)])))
}

fn integer(value: Value) -> Option<i32> {
    match value {
        Value::Array(values) => integer(values.into_iter().next()?),
        Value::Bytes(bytes) => Some(i32::from(*bytes.first()?)),
        value => i32::try_from(value.as_integer()?).ok(),
    }
}

pub(super) fn pose(game: ProjectType, model: &str, info: &dyn Fields, data: Option<&MapData>) -> Option<i32> {
    use ProjectType::*;
    let key = match game {
        DS1 | DS1R => "InitAnimID",
        DS3 | BB | AC6 => "AnimIDs",
        SDT => "AnimID",
        NR => "Unk58",
        ER => "UnkModelMaskAndAnimID",
        _ => return None,
    };
    let raw = integer(field(info, key)?)?;
    let known =
        game == ER && data.is_some_and(|data| data.asset_masks.keys().any(|name| name.eq_ignore_ascii_case(model)));
    pose_value(game, raw, known)
}

fn pose_value(game: ProjectType, raw: i32, known: bool) -> Option<i32> {
    if raw < 0 {
        return None;
    }
    let value = match game {
        ProjectType::ER | ProjectType::NR => raw % 100,
        _ => raw,
    };
    (value > 0 || known).then_some(value)
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub(super) enum Scope {
    Characters,
    Assets,
    Both,
}

#[derive(Debug, Deserialize, TS)]
pub(super) struct Poses {
    viewport: ViewportId,
    scope: Scope,
    hold: bool,
}

pub(super) fn play(cx: TaskContext, args: Poses) -> Result<u32> {
    let scene = cx.read(|project| editor::state::<Scene>(project, args.viewport))?;
    apply(&cx, &scene, None, args.scope, args.hold)
}

pub(super) fn apply(
    cx: &TaskContext,
    scene: &Scene,
    maps: Option<&HashSet<DocId>>,
    scope: Scope,
    hold: bool,
) -> Result<u32> {
    if !is_supported_game(scene.assets.resources.default_pool().project().descriptor.project_type) {
        return Ok(0);
    }
    let targets: Vec<_> = scene
        .drawn
        .read()
        .objects
        .values()
        .filter_map(|object| {
            if maps.is_some_and(|ids| !ids.contains(&object.item.map)) {
                return None;
            }
            let target = object.animation.as_ref()?;
            let pose = match target.source.kind {
                ModelKind::Character if !matches!(scope, Scope::Assets) => None,
                ModelKind::Asset if !matches!(scope, Scope::Characters) => Some(object.item.pose?),
                _ => return None,
            };
            Some((target.id, Arc::downgrade(target), pose))
        })
        .collect();
    let mut started = 0;
    let ticket = scene.animation.queue(targets.iter().map(|(id, _, _)| *id));
    for (_, item, pose) in targets {
        cx.check()?;
        let Some(target) = item.upgrade() else { continue };
        let go = scene.animation.play(
            cx,
            &target,
            |package| match pose {
                Some(id) => package.find_animation(id),
                None => (!package.animations().is_empty()).then_some(0),
            },
            hold,
            &ticket,
        );
        match go {
            Ok(true) => started += 1,
            Ok(false) => (),
            Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
            Err(error) => tracing::warn!("Cannot preview the idle pose of {}: {error}", target.source.name),
        }
    }
    Ok(started)
}

#[test]
fn map_asset_pose_uses_two_digits_and_distinguishes_unset_zero() {
    assert_eq!(pose_value(ProjectType::ER, 120315, true), Some(15));
    assert_eq!(pose_value(ProjectType::ER, 120300, true), Some(0));
    assert_eq!(pose_value(ProjectType::ER, 120300, false), None);
    assert_eq!(pose_value(ProjectType::NR, -1, false), None);
    assert_eq!(pose_value(ProjectType::NR, 100045, false), Some(45));
    assert_eq!(pose_value(ProjectType::AC6, 100045, false), Some(100045));
    assert_eq!(integer(Value::Array(vec![Value::I16(42), Value::I16(17)])), Some(42));
}
