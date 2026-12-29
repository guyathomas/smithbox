//! Mutable viewer controls. All IDs belong to one resolved script revision.
//! Selection and parameter changes invalidate old controls before they can edit it.
use super::{viewport, walking::Walking, world::Answers, Battle};
use crate::{
    editor::LuaView,
    sim::{LuaFiredBy, LuaInputKind, LuaInterrupts, LuaScene, LuaSimAction, LuaSituation},
};
use sb_contract::{AppError, Project, Result};
use sb_render::presenter::ViewportId;
use sb_settings::{Localization, Settings};
use serde::Deserialize;
use ts_rs::TS;

#[derive(Deserialize, TS)]
#[ts(rename = "ChangeLuaBattle")]
pub(super) struct Command {
    stamp: u32,
    viewport: Option<ViewportId>,
    action: Action,
}

#[derive(Deserialize, TS)]
#[ts(rename = "LuaBattleAction")]
#[serde(tag = "kind")]
enum Action {
    Table { name: String },
    ResetInputs,
    Position { distance: f32, bearing: f32 },
    ResetPositions,
    Npc { row: Option<u32> },
    Think { row: Option<u32> },
    Character { name: Option<String> },
    Target { name: Option<String> },
    Number { key: String, value: f64 },
    Boolean { key: String, value: bool },
    Choice { key: String, value: Option<String> },
    Run { playing: bool },
    Play { act: i32 },
    Fire { interrupt: String, effect: Option<i32> },
    ClearInterrupts,
    ClearLog,
    Show { line: usize },
    Frame,
    Walk { active: bool },
    Capture { active: bool },
}

impl Battle {
    pub fn validate(&self, p: &Project, stamp: u32) -> Result<()> {
        if self.stamp != stamp || self.needs_sync(p) {
            return Err(AppError::conflict("The Lua battle goal or its data changed."));
        }
        Ok(())
    }

    fn require_goal(&mut self) -> Result<&mut LuaSituation> {
        self.situation.as_mut().ok_or_else(|| AppError::invalid("No Lua battle goal."))
    }
    fn require_actor(&self, p: &Project) -> Result<()> {
        if self.actors.body.is_none() || !self.actors.fresh {
            return Err(AppError::invalid(p.shared.get::<Localization>().get("LUA_Viewer_No_Character")));
        }
        Ok(())
    }

    fn set_input(&mut self, p: &Project, action: Action) -> Result<()> {
        self.evaluate(p);
        let running = self.simulation.is_running();
        let key = match &action {
            Action::Number { key, .. } | Action::Boolean { key, .. } | Action::Choice { key, .. } => key,
            _ => return Err(AppError::invalid("Expected a Lua situation input.")),
        };
        let input = self
            .require_goal()?
            .inputs_mut()
            .iter_mut()
            .find(|i| i.key == *key)
            .ok_or_else(|| AppError::invalid("Unknown Lua situation input."))?;
        if input.from_npc || running && input.is_live() {
            return Err(AppError::conflict("This Lua situation input is live."));
        }
        match (input.kind, action) {
            (LuaInputKind::Boolean, Action::Boolean { value, .. }) => input.boolean = value,
            (LuaInputKind::Number, Action::Number { value, .. }) if value.is_finite() && (value as f32).is_finite() => {
                input.number = value
            }
            (LuaInputKind::Choice, Action::Choice { value, .. })
                if value.as_ref().is_none_or(|c| input.choices.contains(c)) =>
            {
                input.choice = value
            }
            _ => return Err(AppError::invalid("Invalid value for this Lua input.")),
        }
        self.dirty = true;
        Ok(())
    }

    fn play_act(&mut self, p: &Project, act: i32) -> Result<()> {
        if !self.require_goal()?.goal().acts.contains_key(&act) {
            return Err(AppError::invalid("Unknown Lua act."));
        }
        self.require_actor(p)?;
        self.stop();
        self.evaluate(p);
        let settings = p.shared.get::<Settings>();
        let answers = Answers::from_project(p, &settings.lua_editor, &self.actors);
        let Some(situation) = &mut self.situation else { return Ok(()) };
        let steps = situation.plan_act(&answers.world(true), act, answers.scene.distance());
        self.selected = Some(act);
        self.status = None;
        self.empty_act = steps.is_empty().then_some(act);
        self.apply(vec![LuaSimAction::Play(steps)]);
        Ok(())
    }
}

pub(super) fn perform(p: &mut Project, command: Command) -> Result<u32> {
    use Action::*;
    let state = viewport::runtime(p)?;
    let scene =
        if let Some(id) = command.viewport { Some(sb_render::editor::state::<viewport::Scene>(p, id)?) } else { None };
    let mut b = state.state.lock();
    b.validate(p, command.stamp)?;
    if b.capture.is_some() || scene.as_ref().is_some_and(|s| b.stage != Some(s.token)) {
        return Err(AppError::conflict("The Lua viewport is being captured or changed."));
    }
    let require_scene = || {
        scene
            .as_ref()
            .ok_or_else(|| AppError::invalid(p.shared.get::<Localization>().get("LUA_FirstPerson_No_Viewport")))
    };
    match command.action {
        Show { line } => {
            let id = b.book.id.ok_or_else(|| AppError::invalid("No Lua script."))?;
            let stamp = b.stamp;
            drop(b);
            LuaView::show_line(p, id, line)?;
            return Ok(stamp);
        }
        Table { name } => {
            if !b.require_goal()?.goal().tables.contains(&name) {
                return Err(AppError::invalid("Unknown Lua goal table."));
            }
            b.book.table = Some(name);
            // Keep matching inputs, as for an edit to the same script.
            b.book.stamps = None;
            b.sync(p, false)?;
        }
        ResetInputs => b.sync(p, true)?,
        ResetPositions => {
            b.stop();
            b.actors.reset_positions();
            b.dirty = true;
        }
        Position { distance, bearing } => {
            if !(0.0..=100.).contains(&distance) || !(-180.0..=180.).contains(&bearing) {
                return Err(AppError::invalid("Target distance or bearing out of range."));
            }
            b.actors.placement.distance = distance;
            b.actors.placement.bearing = bearing;
            b.actors.place();
            b.dirty = true;
        }
        Npc { .. } | Character { .. } | Think { .. } | Target { .. } => {
            let mut picks = b.actors.picks.clone();
            match command.action {
                Npc { row } => {
                    picks.npc = row;
                    picks.character = None;
                }
                Character { name } => {
                    picks.character = name.map(super::character::Character::direct);
                    picks.npc = None;
                }
                Think { row } => picks.think = row,
                Target { name } => picks.target = name.map(super::character::Character::direct),
                _ => unreachable!(),
            }
            b.select(p, picks, true)?;
        }
        Choice { .. } | Boolean { .. } | Number { .. } => b.set_input(p, command.action)?,
        Run { playing: true } => {
            b.require_actor(p)?;
            if !b.simulation.is_running() {
                let Battle { simulation, situation, .. } = &mut *b;
                let goal = situation.as_mut().ok_or_else(|| AppError::invalid("No Lua battle goal."))?;
                let actions = simulation.start(goal);
                b.apply(actions);
            }
        }
        Run { playing: false } => b.stop(),
        Play { act } => b.play_act(p, act)?,
        Fire { interrupt, effect } => {
            b.require_actor(p)?;
            let goal = b.require_goal()?.goal();
            let known = if interrupt == LuaInterrupts::ACTIVATE_SPECIAL_EFFECT {
                effect.is_some_and(|id| {
                    goal.observed_sp_effects.iter().any(|o| o.id == id)
                        || goal.interrupt_sp_effects.iter().any(|&(n, _)| n == id)
                })
            } else {
                effect.is_none() && goal.interrupt_types.iter().any(|(i, _)| i == &interrupt)
            };
            if !known || goal.interrupt.is_none() {
                return Err(AppError::invalid("Unknown Lua interrupt."));
            }
            b.fire(p, &p.shared.get::<Settings>().lua_editor, &interrupt, effect, LuaFiredBy::Hand);
        }
        ClearLog => b.actors.time.clear_log(),
        ClearInterrupts => b.interrupts.clear(),
        Frame => {
            require_scene()?;
            b.actors.frame_pending = true;
        }
        Walk { active } => {
            let s = require_scene()?;
            if active {
                if b.actors.body.is_none() {
                    return Err(AppError::invalid(p.shared.get::<Localization>().get("LUA_FirstPerson_No_Character")));
                }
                if b.actors.walking.is_none() {
                    b.actors.walking = Some(Walking::new(s.stage.viewport.camera(), b.actors.scene()));
                    b.actors.frame_pending = false;
                }
            } else if let Some(walk) = b.actors.walking.take() {
                b.actors.placement.walking_front = None;
                s.stage.viewport.move_camera(move |order| walk.restore(order));
            }
            b.dirty = true;
        }
        Capture { active } => {
            require_scene()?;
            if let Some(walking) = &mut b.actors.walking {
                walking.capture(active);
            }
        }
    }
    if let Some(scene) = &scene {
        scene.stage.viewport.changed();
    }
    Ok(b.stamp)
}
