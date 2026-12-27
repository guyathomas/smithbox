use std::sync::Arc;

use sb_contract::{App, AppError, Registry, Result};
use sb_render::presenter::ViewportId;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{Inner, Open};

pub fn register(r: &mut Registry) {
    r.app_query("viewport/animation", |app, viewport| Ok(find(app, viewport)?.panel()));
    r.app_query("viewport/animation/list", |app, viewport| Ok(find(app, viewport)?.list()));
    r.app_edit("viewport/animation/act", |app, args: Act| {
        find(app, args.viewport)?.act(&args.action);
        Ok(())
    });
}

fn find(app: &App, viewport: ViewportId) -> Result<Arc<Inner>> {
    let open = app.shared.get::<Open>();
    let found =
        open.0.lock().iter().filter_map(std::sync::Weak::upgrade).find(|inner| inner.viewport.id() == Some(viewport));
    found.ok_or_else(|| AppError::not_found("The viewport has no animations"))
}

/// What the panel shows of the object it is about
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AnimationPanel {
    pub state: PanelState,
    /// Empty if there is no object
    pub model: String,
    /// The model that the animations are of, if it is another one
    pub shared_from: Option<String>,
    pub playback: Option<Playback>,
    /// How many objects of the viewport wait for their model
    pub starting: usize,
    pub playing: usize,
    /// How many stand still in an animation
    pub held: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "AnimationPanelState")]
pub enum PanelState {
    /// There is no object
    Nothing,
    Loading,
    Failed,
    /// The model has no animations
    Empty,
    Ready,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "AnimationPlayback")]
pub struct Playback {
    /// Its number in the list. `None` if it was begun by something else.
    pub animation: Option<usize>,
    /// In seconds
    pub time: f32,
    pub duration: f32,
    pub frame: i32,
    pub is_playing: bool,
    pub is_looping: bool,
    pub speed: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AnimationRow {
    pub name: String,
    /// It was tried, and can't be read
    pub is_unreadable: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ActOnAnimation")]
struct Act {
    viewport: ViewportId,
    action: AnimationAction,
}

#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[serde(tag = "kind", content = "value")]
pub enum AnimationAction {
    /// The number of the animation in the list
    Play(usize),
    /// Goes on, or stands still. One that is over begins again.
    SetPlaying(bool),
    /// Stands still at a time, in seconds
    Seek(f32),
    SetLooping(bool),
    SetSpeed(f32),
    Stop,
    /// All that the viewport plays
    StopAll,
}

impl Inner {
    fn panel(self: &Arc<Self>) -> AnimationPanel {
        let mut state = self.state.lock();
        let state = &mut *state;
        let [starting, playing, held] = state.counts();
        let mut panel = AnimationPanel {
            state: PanelState::Nothing,
            model: String::new(),
            shared_from: None,
            playback: None,
            starting,
            playing,
            held,
        };
        let Some(object) = &state.shown else { return panel };
        panel.model.clone_from(&object.model);
        let load = self.load_model(&mut state.models, object);
        panel.state = match load.get() {
            _ if !load.is_done() => PanelState::Loading,
            _ if load.has_failed() => PanelState::Failed,
            None => PanelState::Empty,
            Some(model) => {
                let source = model.package.source_model();
                panel.shared_from = (!source.eq_ignore_ascii_case(&object.model)).then(|| source.to_owned());
                PanelState::Ready
            }
        };
        let animator = state.active.get(&object.key).map(|active| &active.animator);
        panel.playback = animator.filter(|animator| animator.clip().is_some()).map(|animator| Playback {
            animation: animator.animation(),
            time: animator.time(),
            duration: animator.duration(),
            frame: animator.frame() as i32,
            is_playing: animator.is_playing(),
            is_looping: animator.is_looping,
            speed: animator.speed,
        });
        panel
    }

    fn list(self: &Arc<Self>) -> Vec<AnimationRow> {
        let mut state = self.state.lock();
        let state = &mut *state;
        let load = state.shown.as_ref().map(|object| self.load_model(&mut state.models, object));
        let model = load.as_ref().and_then(|load| load.get());
        let rows = model.into_iter().flat_map(|model| model.package.animations());
        rows.map(|entry| AnimationRow { name: entry.name.clone(), is_unreadable: entry.is_unreadable() }).collect()
    }

    fn act(self: &Arc<Self>, action: &AnimationAction) {
        let mut state = self.state.lock();
        let state = &mut *state;
        let shown = state.shown.clone();
        let key = shown.as_ref().map(|object| object.key);
        let animator = key.and_then(|key| state.active.get_mut(&key)).map(|active| &mut active.animator);
        match (action, animator) {
            (AnimationAction::StopAll, _) => state.stop_all(),
            (AnimationAction::Stop, _) => key.into_iter().for_each(|key| state.stop(key)),
            (AnimationAction::Play(animation), _) => {
                if let Some(object) = shown {
                    let animation = *animation;
                    return self.queue(state, object, Box::new(move |_| Some(animation)), false);
                }
            }
            (AnimationAction::SetPlaying(is_playing), Some(animator)) => {
                if *is_playing && animator.time() >= animator.duration() {
                    animator.seek(0.0);
                }
                animator.set_playing(*is_playing);
            }
            (AnimationAction::Seek(time), Some(animator)) => {
                animator.set_playing(false);
                animator.seek(*time);
            }
            (AnimationAction::SetLooping(is_looping), Some(animator)) => animator.is_looping = *is_looping,
            (AnimationAction::SetSpeed(speed), Some(animator)) if speed.is_finite() => animator.speed = *speed,
            _ => {}
        }
        self.tell();
    }
}
