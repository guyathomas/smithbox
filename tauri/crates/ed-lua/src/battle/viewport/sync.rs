use super::{runtime, Scene};
use crate::{
    battle::{actors::Picks, time::Prepared},
    editor,
};
use sb_contract::{AppError, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_render::{editor::state, presenter::ViewportId};
use sb_settings::Settings;
use serde::Deserialize;
use ts_rs::TS;

#[derive(Deserialize, TS)]
#[ts(rename = "SyncLuaBattle")]
pub(super) struct Sync {
    pub viewport: Option<ViewportId>,
    pub reload: bool,
}

struct Request {
    stamp: u32,
    picks: Picks,
    variation: Option<i32>,
    body: bool,
    time: bool,
    target: bool,
}

pub(super) fn sync(cx: &TaskContext, args: Sync) -> Result<u32> {
    let runtime = cx.read(runtime)?;
    let _worker = runtime.worker.lock();
    cx.check()?;
    let check_capture = |held: &super::Battle| {
        if held.capture.is_some() {
            Err(AppError::conflict("The Lua scene is being captured."))
        } else {
            Ok(())
        }
    };
    check_capture(&runtime.state.lock())?;
    let read = args.reload || cx.read(|p| Ok(runtime.state.lock().needs_sync(p)))?;
    if read {
        editor::read_library(cx)?;
    }
    let stamp = cx.read(|p| {
        let mut state = runtime.state.lock();
        check_capture(&state)?;
        state.sync(p, false)?;
        Ok(state.stamp)
    })?;
    let Some(viewport) = args.viewport else { return Ok(stamp) };
    let stale = || AppError::conflict("The Lua scene changed while reading its resources.");
    let (scene, project, request) = cx.read(|p| {
        let scene = state::<Scene>(p, viewport)?;
        let b = runtime.state.lock();
        if b.stage != Some(scene.token) || b.stamp != stamp {
            return Err(stale());
        }
        let a = &b.actors;
        let body = a.picks.character.is_some() && (args.reload || a.body.is_none());
        let target = a.picks.target.is_some() && (args.reload || a.target.is_none());
        let time = body || a.picks.character.is_some() && (!a.fresh || !a.time.prepared.matches(p));
        let request = Request { stamp, picks: a.picks.clone(), variation: a.variation(), body, time, target };
        Ok((scene, p.parts.get::<ProjectModel>()?.clone(), request))
    })?;
    let actor = request.picks.character.as_ref();
    let target = request.picks.target.as_ref();
    if actor.is_some() || target.is_some() {
        scene.preview.sync(cx, args.reload, None)?;
    }
    let mut errors = vec![];
    let mut load = |c: &crate::battle::character::Character| -> Result<_> {
        match c.load(cx, &scene.assets, &scene.stage, &project) {
            Ok(body) => Ok(Some(body)),
            Err(error) => {
                cx.check()?;
                errors.push(error.message);
                Ok(None)
            }
        }
    };
    let body = actor.filter(|_| request.body).map(&mut load).transpose()?.flatten();
    let other = target.filter(|_| request.target).map(load).transpose()?.flatten();
    let prepared = actor
        .filter(|_| request.time && (!request.body || body.is_some()))
        .map(|c| Prepared::load(cx, &project, c, request.variation, &scene.stage, &scene.assets))
        .transpose()?;
    cx.check()?;
    cx.read(|p| {
        let registered = state::<Scene>(p, viewport)?;
        let mut held = runtime.state.lock();
        check_capture(&held)?;
        if registered.token != scene.token
            || held.stage != Some(scene.token)
            || held.stamp != request.stamp
            || held.needs_sync(p)
            || held.actors.picks != request.picks
            || prepared.as_ref().is_some_and(|t| !t.matches(p))
        {
            return Err(stale());
        }
        let actors = &mut held.actors;
        if let Some(prepared) = prepared {
            if let Some(body) = body {
                actors.install(body, prepared);
            } else {
                if !actors.fresh {
                    if let Some(body) = &mut actors.body {
                        body.set_offsets(actors.npc.as_ref());
                    }
                    actors.idle();
                }
                actors.time.reset();
                actors.time.prepared = prepared;
                actors.fresh = true;
            }
        }
        if let Some(target) = other {
            actors.install_target(target);
        }
        if request.body || request.target {
            actors.problem = (!errors.is_empty()).then(|| errors.join("\n"));
        }
        actors.publish(0., &p.shared.get::<Settings>().lua_editor);
        scene.stage.viewport.changed();
        Ok(held.stamp)
    })
}
