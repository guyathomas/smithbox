//! Lets the simulation and the interrupts go through a fight that the parity app's ScriptLuaSim had in C#. The player that
//! plays the acts isn't part of the crate, so what it did in C# is in the fight, and here a stand-in keeps what it was told.

use std::sync::Arc;

use ed_lua::sim::{
    LuaActStep, LuaBattleGoal, LuaFiredBy, LuaInterrupts, LuaLibrary, LuaSimAction, LuaSimulation, LuaSituation,
    LuaStepKind, LuaWorld,
};
use sb_lua::lua_lang::parse;

use crate::describe::{interrupt, number, steps, ScriptedNpc, ScriptedScene};

/// What the C#'s viewer and player are after a frame
#[derive(Default)]
struct Stage {
    holds: bool,
    status: Option<String>,
    /// The steps that play. `None` when nothing does.
    plays: Option<Vec<LuaActStep>>,
    /// The clip that was asked for in this frame, and whether it loops
    clip: Option<(i64, bool)>,
}

const STANDS: (i64, bool) = (0, true);

impl Stage {
    fn run(&mut self, actions: Vec<LuaSimAction>, heard: &[&str]) {
        for action in actions {
            match action {
                LuaSimAction::HoldWhenDone(holds) => self.holds = holds,
                LuaSimAction::Status(status) => self.status = status.map(|status| status.to_string()),
                LuaSimAction::Stop => self.plays = None,
                LuaSimAction::Idle => (self.plays, self.clip) = (None, Some(STANDS)),
                LuaSimAction::Play(steps) => {
                    let steps = steps.into_iter().filter(|step| step.kind != LuaStepKind::Other);
                    self.plays = Some(steps.collect());
                }
            }
        }
        // What the player did then. A wait has no clip of its own: the character stands.
        for heard in heard {
            if let Some(clip) = heard.strip_prefix("clip ") {
                self.clip = Some((clip.parse().unwrap(), false));
            } else if *heard == "finished" {
                self.plays = None;
                self.clip = if self.holds { self.clip } else { Some(STANDS) };
            }
        }
    }
}

/// The frames that differ, the C#'s first
pub fn differences(
    source: &str,
    library: &Arc<LuaLibrary>,
    npc: i32,
    set: &[f64],
    frames: &[String],
) -> Vec<(String, String)> {
    let goal = Arc::new(LuaBattleGoal::read(&Arc::new(parse(source)), None).unwrap());
    let mut situation = LuaSituation::new(goal, library.clone());
    situation.inputs_mut().iter_mut().zip(set).for_each(|(input, &value)| input.number = value);
    assert_eq!(situation.inputs().len(), set.len());
    let npc = ScriptedNpc(npc);
    let mut simulation = LuaSimulation::default();
    let mut interrupts = LuaInterrupts::default();
    let (mut stage, mut rolls, mut version) = (Stage::default(), 0, 0);
    let mut different = Vec::new();

    for frame in frames {
        let parts: Vec<&str> = frame.split('\t').collect();
        let &[what, numbers, scene, heard, expected] = parts.as_slice() else { panic!("{frame}") };
        let floats = |text: &str| text.split(' ').filter_map(|n| n.parse().ok()).collect::<Vec<f64>>();
        let numbers = floats(numbers);
        let stands = floats(scene);
        let scene =
            ScriptedScene { distance: stands[0], target_angle_from_self: stands[1], self_angle_from_target: stands[2] };
        let world = LuaWorld { scene: Some(&scene), npc: Some(&npc) };
        let heard: Vec<&str> = heard.split(',').filter(|heard| !heard.is_empty()).collect();
        stage.clip = None;

        let actions = match what {
            "start" => simulation.start(&mut situation),
            "stop" => simulation.stop(&mut situation),
            "clear" => {
                interrupts.clear();
                Vec::new()
            }
            "update" => {
                let mut random = || {
                    rolls += 1;
                    numbers[1]
                };
                simulation.update(numbers[0] as f32, &mut situation, &world, true, &mut random)
            }
            "loading" => simulation.update(numbers[0] as f32, &mut situation, &world, false, &mut || 0.0),
            "effect" | "target effect" => {
                let id = numbers[0] as i32;
                if what == "effect" {
                    interrupts.sp_effect_activated(id);
                } else {
                    interrupts.target_sp_effect_activated(id);
                }
                interrupts.update(&mut situation, &world, &mut simulation, numbers[1] as f32, stands[0])
            }
            // (what of the player's steps still plays is the player's business)
            "next" => Vec::new(),
            what => {
                let kind = (what.strip_prefix("fire ").unwrap(), Some(numbers[0] as i32));
                let time = numbers[1] as f32;
                interrupts.fire(kind, LuaFiredBy::Hand, &mut situation, &world, &mut simulation, time, stands[0])
            }
        };
        stage.run(actions, &heard);
        for heard in &heard {
            match heard.strip_prefix("clip ") {
                Some(clip) => simulation.clip_started(clip.parse().unwrap()),
                None => simulation.finished(),
            }
        }

        let yes = |value: bool| if value { "y" } else { "n" };
        let clip = match stage.clip {
            Some((clip, loops)) => format!("{clip}{}", if loops { " loop" } else { "" }),
            None => "-".into(),
        };
        let mut actual = format!(
            "{}{} {} {} rolls {rolls} status {} clip {clip} plays {} fired {} ",
            yes(simulation.is_running()),
            yes(stage.holds),
            simulation.current().map_or("-".into(), |c| format!("{}:{}", c.act, number(c.percent))),
            simulation.history().len(),
            stage.status.as_deref().unwrap_or("-"),
            stage.plays.as_ref().map_or("-".into(), steps),
            interrupts.version(),
        );
        match interrupts.history().last().filter(|_| interrupts.version() != version) {
            None => actual.push('-'),
            Some(firing) => {
                let by = match firing.fired_by {
                    LuaFiredBy::Hand => "by hand",
                    LuaFiredBy::TimeAct => "by the TAE",
                    LuaFiredBy::TargetSpEffect => "by a SpEffect on you",
                    LuaFiredBy::Player(_) => "by the player",
                };
                let time = number(firing.scene_time.into());
                let count = interrupts.history().len();
                actual.push_str(&format!("{count} {by} at {time} {}", interrupt(&firing.result)));
            }
        }
        version = interrupts.version();

        // The clip of a wait and of a step after the first is the player's choice
        let is_same = expected == actual || {
            let without_clip = |state: &str| {
                let (before, after) = state.split_once(" clip ").unwrap();
                format!("{before}{}", &after[after.find(" plays ").unwrap()..])
            };
            let is_waiting = expected.contains(" clip 0 loop plays ") && stage.plays.is_some();
            (what == "next" || is_waiting) && without_clip(expected) == without_clip(&actual)
        };
        if !is_same {
            different.push((format!("{frame:?}"), actual));
        }
    }

    // Without a character it stops when the next act is due
    simulation.start(&mut situation);
    let world = LuaWorld { scene: None, npc: Some(&npc) };
    let stopped = simulation.update(1.0, &mut situation, &world, true, &mut || 0.0);
    let expected = [LuaSimAction::HoldWhenDone(false), LuaSimAction::Idle];
    assert!(stopped == expected && !simulation.is_running() && !situation.live, "{stopped:?}");
    different
}
