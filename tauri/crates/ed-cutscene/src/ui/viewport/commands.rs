//! Commands from the cutscene panels. A UI action applies only to the
//! picture its controls came from. The active cut can change between IPC calls.
use super::{
    actors::ActorState,
    audio::Caption,
    cameras, chosen,
    ground::{Collision, Standing},
    owner::{Pick, State},
    timing::Clock,
    Choices, Scene,
};
use crate::{
    core::{
        camera::{Axes, CameraMode},
        placement::root_of,
    },
    ui::{
        camera,
        scene::is_human,
        views::{self, CutsceneViews},
        words,
    },
};
use ed_preview::{
    composition::Characters,
    wardrobe::{self, Dressing, NamedPart},
};
use sb_contract::{event::ViewChange, AppError, DocId, Project, Result};
use sb_render::{editor, fx::effects::Stats, presenter::ViewportId};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Serialize, TS)]
pub(super) struct Character {
    id: u32,
    event: Option<u32>,
    name: String,
    model: Option<String>,
    bones: Option<usize>,
    movable: bool,
    cast: Option<Cast>,
    state: ActorState,
    player: bool,
}
#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct Cast {
    map: String,
    part: String,
    npc_param: i32,
    chara_init: Option<i32>,
    masks: Option<usize>,
}
#[derive(Serialize, TS)]
pub(super) struct Scenery {
    map: String,
    parts: usize,
    characters: usize,
    standing: Standing,
    collisions: Vec<Collision>,
    chosen: Option<String>,
}
#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct CutscenePicture {
    pub ticket: u32,
    doc: Option<DocId>,
    cut: Option<u32>,
    docs: Vec<DocId>,
    scenery: Option<Scenery>,
    actors: Vec<Character>,
    selected_actor: Option<u32>,
    effects: Option<usize>,
    audio: bool,
    composite: bool,
    outfit: Dressing,
    clothes: Vec<NamedPart>,
    problems: Vec<String>,
    picking: Option<Pick>,
    pick_request: u32,
    picked: Option<Picked>,
}

#[derive(Serialize, TS)]
pub(super) struct Picked {
    serial: u32,
    pick: Pick,
    position: Option<(f32, f32, f32)>,
}

impl CutscenePicture {
    pub fn of(p: &Project, view: u32, state: &State, mut docs: Vec<DocId>) -> Result<Self> {
        let current = state.current.as_ref();
        let script = current.map(|c| &c.script);
        let key = script.map(|s| &s.key);
        if let Some(key) = key {
            docs.extend(key.docs());
        }
        let actors = current.map_or_else(Vec::new, |c| {
            c.script
                .roles
                .iter()
                .zip(&c.states)
                .map(|(actor, status)| Character {
                    id: actor.id,
                    event: actor.event,
                    name: actor.name.clone(),
                    model: actor.model.clone(),
                    bones: actor.track.as_ref().map(|track| track.skeleton.bones.len()),
                    movable: actor.animation.is_some() && actor.track.as_ref().is_some_and(|t| t.clip.is_some()),
                    cast: actor.cast.as_ref().map(|e| Cast {
                        map: e.map.clone(),
                        part: e.part.clone(),
                        npc_param: e.npc_param,
                        chara_init: actor.model.as_deref().is_some_and(is_human).then_some(e.chara_init),
                        masks: ed_map::scene::backdrop::npc_masks(p, e.npc_param)
                            .map(|mask| mask.iter().filter(|&&x| x).count()),
                    }),
                    state: status.clone(),
                    player: actor.dress_as_player,
                })
                .collect()
        });
        let scenery = current.and_then(|c| {
            let map = c.map.as_ref()?;
            let chosen = chosen(p, &c.script.key.file, &map.key.name);
            Some(Scenery {
                map: map.key.name.clone(),
                parts: map.backdrop.parts.len(),
                characters: map.backdrop.parts.iter().filter(|p| p.character).count(),
                standing: state.standing.clone(),
                collisions: map.ground.collisions.clone(),
                chosen: chosen.map(str::to_owned),
            })
        });
        // Character Preview dresses the view's c0000, including before
        // a cut with the player (or even a file) has been selected.
        let outfit = super::outfit(p, view);
        let (composite, clothes) = match Characters::of(p) {
            Ok(people) => (true, wardrobe::describe(p, &outfit.resolve(&people, None))?),
            Err(_) => (false, vec![]),
        };
        Ok(Self {
            ticket: state.ticket,
            doc: key.map(|k| k.doc),
            cut: key.map(|k| k.cut),
            docs,
            actors,
            selected_actor: match state.selection {
                Some(super::gizmo::Selection::Actor(id)) => Some(id),
                _ => None,
            },
            effects: current
                .filter(|c| c.script.key.effects)
                .map(|c| c.effects.as_ref().map_or(0, super::effects::Effects::count)),
            audio: key.is_some_and(|k| k.audio.is_some()),
            scenery,
            composite,
            outfit,
            clothes,
            problems: script.map(|s| s.problems.clone()).unwrap_or_default(),
            picking: state.picking,
            pick_request: state.pick_request,
            picked: state.hit.map(|h| Picked {
                serial: h.serial,
                pick: h.pick,
                position: h.point.map(|at| (at.x, at.y, at.z)),
            }),
        })
    }
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct CutsceneOverlay {
    ticket: u32,
    frame: f32,
    through: bool,
    camera: Option<String>,
    subtitles: Vec<String>,
    fade: Option<[f32; 4]>,
    effects: Option<Stats>,
    warning: Option<String>,
}

pub(super) fn overlay(p: &Project, id: ViewportId) -> Result<CutsceneOverlay> {
    let scene = editor::state::<Scene>(p, id)?;
    let state = scene.state.lock();
    let current = state.current.as_ref();
    let script = current.map(|c| &c.script);
    let settings = p.shared.get::<Settings>();
    let options = &settings.cutscene_editor;
    let frame = state.frame;
    let camera = script.and_then(|s| cameras::active(&s.cameras, frame)).map(|c| c.name.clone());
    let fade = script.filter(|_| options.CutsceneEditor_Display_Fades).and_then(|s| s.fades.at(frame));
    let subtitles = script
        .filter(|_| options.CutsceneEditor_Display_Subtitles)
        .map_or_else(Vec::new, |s| Caption::lines(&s.key.captions, frame));
    Ok(CutsceneOverlay {
        ticket: state.ticket,
        frame,
        through: state.through,
        camera,
        subtitles,
        fade,
        effects: current.and_then(|c| c.effects.as_ref()).map(|e| e.stats),
        warning: state.warning.clone(),
    })
}

#[derive(Deserialize, TS)]
pub(super) struct Pose {
    viewport: ViewportId,
    ticket: u32,
    cut: u32,
    frame: f32,
    playing: bool,
    scale: f32,
}

pub(super) fn pose(p: &mut Project, input: Pose) -> Result<()> {
    let scene = editor::state::<Scene>(p, input.viewport)?;
    if !input.frame.is_finite() || !input.scale.is_finite() {
        return Err(AppError::invalid("Invalid playback position"));
    }
    let mut state = scene.state.lock();
    if state.ticket != input.ticket {
        return Ok(());
    }
    let Some(current) = state.current.as_mut().filter(|c| c.script.key.cut == input.cut) else { return Ok(()) };
    let settings = p.shared.get::<Settings>();
    let options = &settings.cutscene_editor;
    let rate = if input.playing { options.CutsceneEditor_Playback_Speed } else { 0. };
    let frame = input.frame.clamp(0., (current.script.frames - 1) as f32);
    let repeat = options.CutsceneEditor_Loop && !options.CutsceneEditor_Continue_To_Next_Cut;
    let clock = Clock::new(frame, current.script.frames, current.script.fps, rate, repeat);
    if let Some(audio) = &mut current.audio {
        audio.arm(frame, input.playing);
    }
    state.scale = input.scale.clamp(0.25, 8.);
    state.clock = clock;
    if state.capture.is_none() {
        state.dirty = true;
        scene.stage.viewport.changed();
    }
    Ok(())
}

#[derive(Deserialize, TS)]
pub(super) struct Choose {
    viewport: ViewportId,
    ticket: u32,
    choice: CutsceneChoice,
}
#[derive(Deserialize, TS)]
#[serde(tag = "kind")]
enum CutsceneChoice {
    Clothes { outfit: Dressing },
    Stand { collision: Option<String> },
    Pick { for_tool: Pick, request: u32, active: bool },
    Key { camera: u32, frame: i32 },
    Frame,
}

fn stale() -> AppError {
    AppError::conflict("The cutscene changed. Wait for the viewport to refresh.")
}
pub(super) fn choose(p: &mut Project, args: Choose) -> Result<()> {
    let scene = editor::state::<Scene>(p, args.viewport)?;
    super::verify(p, scene.view, args.viewport)?;
    let mut state = scene.state.lock();
    if state.ticket != args.ticket || state.busy() {
        return Err(stale());
    }
    let now = state.current.as_ref();
    if now.is_some_and(|c| !c.script.key.selected(p, scene.view)) {
        return Err(stale());
    }
    match args.choice {
        CutsceneChoice::Clothes { outfit } => {
            let characters = Characters::of(p)?;
            outfit.validate(&characters)?;
            if p.shared.get::<Settings>().cutscene_editor.CutsceneEditor_Diagnostics_Log {
                let appearance = outfit.resolve(&characters, None);
                let parts = appearance.parts.iter().map(|part| part.name.as_str()).collect::<Vec<_>>().join(", ");
                tracing::info!("{}", words(p, "CUTSCENE_Player_Dressed", &[&parts]));
            }
            p.parts.get_or_default::<Choices>().outfits.insert(scene.view, outfit);
        }
        CutsceneChoice::Stand { collision } => {
            let now = now.ok_or_else(stale)?;
            let map = now.map.as_ref().ok_or_else(stale)?;
            if collision
                .as_ref()
                .is_some_and(|s| !map.ground.collisions.iter().any(|c| s.eq_ignore_ascii_case(&c.name)))
            {
                return Err(AppError::not_found("That collision is not in the map"));
            }
            let selection = (now.script.key.file.to_ascii_lowercase(), map.key.name.to_ascii_lowercase());
            let map = &mut p.parts.get_or_default::<Choices>().collisions;
            if let Some(name) = collision {
                map.insert(selection, name);
            } else {
                map.remove(&selection);
            }
            drop(state);
            return CutsceneViews::tell_all(p);
        }
        CutsceneChoice::Pick { for_tool, request, active } => {
            let now = now.ok_or_else(stale)?;
            if !active && (state.picking != Some(for_tool) || request != state.pick_request) {
                return Ok(());
            }
            if active && now.map.as_ref().is_none_or(|m| m.ground.collisions.is_empty()) {
                return Err(AppError::refused(words(p, "CUTSCENE_Place_Pick_Missed", &[])));
            }
            state.picking = active.then_some(for_tool);
            state.pick_request = request;
            state.hit = None;
            scene.stage.viewport.changed();
        }
        CutsceneChoice::Key { camera, frame } => {
            let now = now.ok_or_else(stale)?;
            let free = scene.stage.viewport.camera();
            let settings = p.shared.get::<Settings>();
            if settings.cutscene_editor.CutsceneEditor_Look_Through_Camera {
                return Err(AppError::refused(words(p, "CUTSCENE_Keys_From_View_Disabled_TT", &[])));
            }
            if !now.script.cameras.iter().any(|c| c.id == camera) {
                return Err(stale());
            }
            let key = now.script.key.clone();
            drop(state);
            sb_edit::Edit::take_back(p)?;
            if !key.selected(p, scene.view) {
                return Err(stale());
            }
            camera::edit_keys(p, scene.view, camera, "CUTSCENE_Keys_From_View", |keys, cam, script| {
                if keys.mode == CameraMode::Vanilla {
                    return Err(AppError::refused("The camera plays the game's motion"));
                }
                let frame = frame.clamp(0, camera::last_frame(cam).ok_or_else(stale)?);
                let root = root_of(&script.placements, cam.resource.parent.id(), frame as f32);
                let mut pose = cameras::local(&free, root, &settings).ok_or_else(stale)?;
                let base = cam.base_pose(frame as f32).ok_or_else(stale)?;
                let axes = Axes::from_settings(&settings);
                pose.bone.scale = cam.pose(frame as f32, &axes).unwrap_or(base).bone.scale;
                let key = keys.key_for(frame, pose, base, keys.nearest(frame), &axes);
                let mut all = keys.keys().to_vec();
                all.push(key);
                keys.set_keys(all);
                Ok(Some(frame))
            })?;
            return Ok(());
        }
        CutsceneChoice::Frame => {
            if p.shared.get::<Settings>().cutscene_editor.CutsceneEditor_Look_Through_Camera {
                return Err(stale());
            }
            if let Some(bounds) = now.ok_or_else(stale)?.bounds(state.frame) {
                editor::frame(&scene.stage.viewport, bounds)
            }
            return Ok(());
        }
    }
    drop(state);
    views::emit(p, scene.view, ViewChange::Active);
    Ok(())
}
