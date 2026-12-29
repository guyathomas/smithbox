//! Localized, data-only view of LuaBattleView. The GUI polls the clock, but
//! a stopped situation reuses its evaluation and its per-act plans.
mod cast;
mod goal;
mod interrupts;
mod text;

use super::{
    time, viewport,
    world::{Answers, Role},
    Battle,
};
use crate::sim::{LuaActStep, LuaScene};
use sb_contract::{Project, Result};
use sb_settings::{Localization, Settings};
use serde::Serialize;
use std::collections::BTreeMap;
use ts_rs::TS;

#[derive(Default)]
pub(super) struct Plans {
    acts: BTreeMap<i32, Vec<LuaActStep>>,
    distance: f64,
    role: Option<i32>,
}

impl Battle {
    pub fn evaluate(&mut self, p: &Project) {
        let Some(situation) = &mut self.situation else { return };
        let settings = p.shared.get::<Settings>();
        let answers = Answers::from_project(p, &settings.lua_editor, &self.actors);
        let world = answers.world(true);
        if self.simulation.is_running() {
            self.simulation.apply_live(situation, &world);
            self.dirty = true;
        }
        if self.dirty || self.plans.role != answers.role.id || self.result.is_none() {
            self.plans.role = answers.role.id;
            self.result = Some(situation.evaluate(&world));
            self.plans.acts.clear();
            self.dirty = false;
        }
        let distance = answers.scene.distance();
        if self.plans.acts.is_empty() || (self.plans.distance - distance).abs() > 0.25 {
            self.plans.acts.clear();
            self.plans.distance = distance;
        }
    }
    fn plan(&mut self, p: &Project) {
        self.evaluate(p);
        let Some(situation) = &mut self.situation else { return };
        let settings = p.shared.get::<Settings>();
        let answers = Answers::from_project(p, &settings.lua_editor, &self.actors);
        let goal = situation.goal().clone();
        let distance = self.plans.distance;
        for &id in goal.acts.keys() {
            self.plans.acts.entry(id).or_insert_with(|| situation.plan_act(&answers.world(true), id, distance));
        }
    }
}

#[derive(Serialize, TS)]
#[ts(rename = "LuaBattleState")]
pub(crate) struct State {
    stamp: u32,
    stale: bool,
    loading: bool,
    script: Option<u32>,
    name: String,
    character: Option<String>,
    why: Option<String>,
    goal: Option<goal::Goal>,
    cast: cast::Cast,
    running: bool,
    selected: Option<i32>,
    current: Option<(i32, f64)>,
    recent: Vec<i32>,
    history: Vec<interrupts::Firing>,
    role: Option<i32>,
    changes_in: Option<f32>,
    status: Option<String>,
    problem: Option<String>,
    walk: Option<cast::Walk>,
    now: f32,
    time: time::Report,
}

pub(super) fn state(p: &Project, (): ()) -> Result<State> {
    let runtime = viewport::runtime(p)?;
    let mut b = runtime.state.lock();
    let words = p.shared.get::<Localization>();
    let settings = p.shared.get::<Settings>();
    let stale = b.needs_sync(p) || b.actors.fresh && !b.actors.time.prepared.matches(p);
    if !stale {
        b.plan(p);
    }
    let a = &b.actors;
    let role = Role::at(&settings.lua_editor, a.time.now);
    let status = b
        .status
        .as_ref()
        .map(|message| text::message(&words, message))
        .or_else(|| b.empty_act.map(|act| words.format("LUA_Viewer_Act_Nothing", &[&act])));
    let why = if b.book.id.is_none() {
        Some(words.get("LUA_Script_None_Selected").to_owned())
    } else {
        b.book.why.map(|key| words.get(key).to_owned())
    };
    Ok(State {
        stamp: b.stamp,
        stale,
        loading: runtime.loading(),
        script: b.book.id,
        name: b.book.name.clone(),
        character: b.book.character.clone(),
        why,
        goal: goal::read(p, &words, &b),
        cast: cast::read(p, &words, a)?,
        running: b.simulation.is_running(),
        selected: b.selected,
        current: b.simulation.current().map(|pick| (pick.act, pick.percent)),
        recent: b.simulation.history().iter().rev().skip(1).take(9).map(|pick| pick.act).collect(),
        history: b.interrupts.history().iter().rev().take(6).map(|f| interrupts::firing(&words, f)).collect(),
        role: role.id,
        changes_in: role.changes_in,
        status,
        problem: a.problem.clone(),
        walk: cast::walk(&words, a),
        now: a.time.now,
        time: a.time.report(&words),
    })
}

pub(super) fn log(p: &Project, stamp: u32) -> Result<Vec<time::Log>> {
    let runtime = viewport::runtime(p)?;
    let state = runtime.state.lock();
    state.validate(p, stamp)?;
    Ok(state.actors.time.log.iter().cloned().collect())
}
