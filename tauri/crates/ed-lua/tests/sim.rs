//! Battle goals, their situations, interrupts and simulation, as C#'s Lua Editor has them. The fixtures are made by
//! `parity-app/Generators/ScriptLuaSim.cs`, but for `npc_*.json` (see `sim_npc.rs`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use ed_lua::sim::{
    format_input, format_number, looks_like_constant, LuaBattleGoal, LuaFiredBy, LuaInterrupts, LuaNoBattleGoal,
    LuaSimAction, LuaSimMessage, LuaSimulation, LuaSituation, LuaWorld,
};
use sb_lua::lua_lang::{parse, LuaArgument};
use serde::de::DeserializeOwned;
use serde::Deserialize;

#[path = "sim/describe.rs"]
mod describe;
#[path = "sim/fight.rs"]
mod fight;

use describe::ScriptedScene;

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sim").join(name);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Script {
    name: String,
    source: String,
    seed: u32,
    expected: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fight {
    name: String,
    source: String,
    npc: i32,
    set: Vec<f64>,
    frames: Vec<String>,
    stopped: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Numbers {
    numbers: Vec<[String; 3]>,
    names: Vec<(String, bool)>,
}

/// What a script says of its goals, and what comes of its situation for a few inputs, scenes and characters: weights,
/// notes, plans of every act, interrupts.
#[test]
fn goals_and_situations_match() {
    let library: Vec<String> = fixture("library.json");
    let scripts: Vec<Script> = fixture("goals.json");
    assert!(scripts.len() > 40);
    for Script { name, source, seed, expected } in scripts {
        let actual = describe::describe(&source, &library, seed);
        let differences = describe::differences(&expected, &actual);
        assert!(differences.is_empty(), "{name}: {differences:#?}");
    }
}

/// The same again: a situation has nothing left of the last one's order or randomness.
#[test]
fn results_are_the_same_every_time() {
    let library: Vec<String> = fixture("library.json");
    for Script { name, source, seed, .. } in fixture::<Vec<Script>>("goals.json") {
        let twice = [(); 2].map(|()| describe::describe(&source, &library, seed));
        assert_eq!(twice[0], twice[1], "{name}");
    }
}

#[test]
fn fights_match() {
    let library = describe::library(&fixture::<Vec<String>>("library.json"));
    let fights: Vec<Fight> = fixture("fights.json");
    assert!(fights.len() > 10);
    for Fight { name, source, npc, set, frames, stopped } in fights {
        assert!(stopped, "{name}");
        let differences = fight::differences(&source, &library, npc, &set, &frames);
        assert!(differences.is_empty(), "{name}: {differences:#?}");
    }
}

/// What takes longer than the fights of the fixtures.
#[test]
fn waits_and_keeps_histories() {
    let script = "
        RegisterTableGoal(GOAL_Slow_Battle, 'x')
        Goal.Activate = function (self, ai, goal)
            w[1] = ai:GetNumber(1)
            f[1] = REGIST_FUNC(ai, goal, Act)
            Common_Battle_Activate(ai, goal, w, f, 5)
        end
        function Act(ai, goal) goal:AddSubGoal(GOAL_COMMON_Wait, 1) end
        Goal.Interrupt = function (self, ai, goal) return false end";
    let goal = Arc::new(LuaBattleGoal::read(&Arc::new(parse(script)), None).unwrap());
    let mut situation = LuaSituation::new(goal, Arc::default());
    let mut simulation = LuaSimulation::default();
    let mut interrupts = LuaInterrupts::default();
    let scene = ScriptedScene { distance: 1.0, target_angle_from_self: 0.0, self_angle_from_target: 0.0 };
    let world = LuaWorld { scene: Some(&scene), npc: None };
    let mut random = || 0.5;

    // Without any weight it tries again after a second
    simulation.start(&mut situation);
    let actions = simulation.update(0.5, &mut situation, &world, true, &mut random);
    assert_eq!(actions, [LuaSimAction::Status(Some(LuaSimMessage::NoWeight)), LuaSimAction::Idle]);
    situation.inputs_mut()[0].number = 10.0;
    assert_eq!(simulation.update(0.96875, &mut situation, &world, true, &mut random), []);
    let actions = simulation.update(0.03125, &mut situation, &world, true, &mut random);
    assert!(matches!(actions.as_slice(), [LuaSimAction::Status(None), LuaSimAction::Play(_)]), "{actions:?}");

    for count in 1..=70 {
        assert_eq!(simulation.history().len(), count.min(50));
        assert_eq!(interrupts.history().len(), (count - 1).min(30));
        simulation.finished();
        simulation.update(0.0, &mut situation, &world, true, &mut random);
        let kind = ("Damaged", None);
        interrupts.fire(kind, LuaFiredBy::Hand, &mut situation, &world, &mut simulation, count as f32, 1.0);
        assert_eq!(interrupts.version(), count as u64);
        assert_eq!(interrupts.history().last().unwrap().scene_time, count as f32);
    }
}

/// What an interrupt and an act picked again do to the clocks: the fights of the fixtures have neither
#[test]
fn interrupts_and_picks_set_the_clocks() {
    let script = "
        TacCtrlFuncArr[1] = function (ai, goal)
            local tbl = {}
            tbl[1] = ai:GetNumber(1)
            EZOP_SetCoolTime(ai, tbl, 2, 5, 0)
            EZOP_SetCoolTime(ai, tbl, 1, 5, 20)
            return EZOP_MakeActLotTable(tbl)
        end
        OpSetArr[1] = {[1] = function (ai, goal) goal:AddSubGoal(GOAL_COMMON_Wait, 1) end}
        function Setup(ai) EZOP_SetUpInterruptFunc(ai, Taken) end
        function Taken(ai, goal)
            if ai:IsInterupt(INTERUPT_Damaged) then
                goal:AddSubGoal(GOAL_COMMON_Wait, 2)
                goal:AddSubGoal(GOAL_COMMON_Other, 3)
            end
            return true
        end";
    let goal = Arc::new(LuaBattleGoal::read(&Arc::new(parse(script)), None).unwrap());
    let mut situation = LuaSituation::new(goal, Arc::default());
    let mut simulation = LuaSimulation::default();
    let mut interrupts = LuaInterrupts::default();
    let scene = ScriptedScene { distance: 1.0, target_angle_from_self: 0.0, self_angle_from_target: 0.0 };
    let world = LuaWorld { scene: Some(&scene), npc: None };
    let mut random = || 0.5;
    let is_picked = |actions: &[LuaSimAction]| matches!(actions, [LuaSimAction::Status(None), LuaSimAction::Play(_)]);

    // It waits for a second as there is no weight, but an interrupt without steps has the next act picked at once
    simulation.start(&mut situation);
    simulation.update(0.0, &mut situation, &world, true, &mut random);
    situation.inputs_mut().iter_mut().find(|input| input.key == "ai:GetNumber(1)").unwrap().number = 10.0;
    assert_eq!(simulation.update(0.25, &mut situation, &world, true, &mut random), []);
    let mut fire = |kind, simulation: &mut LuaSimulation, situation: &mut LuaSituation| {
        interrupts.fire((kind, None), LuaFiredBy::Hand, situation, &world, simulation, 0.0, 1.0)
    };
    let interrupted = LuaSimAction::Status(Some(LuaSimMessage::Interrupted));
    assert_eq!(fire("Shoot", &mut simulation, &mut situation), [LuaSimAction::Stop, interrupted.clone()]);
    assert!(is_picked(&simulation.update(0.0, &mut situation, &world, true, &mut random)));

    // Its steps play, but for those that can't be shown
    let actions = fire("Damaged", &mut simulation, &mut situation);
    let [first, LuaSimAction::Play(steps)] = actions.as_slice() else { panic!("{actions:?}") };
    assert_eq!(first, &interrupted);
    assert_eq!(steps.iter().map(|step| step.life).collect::<Vec<_>>(), [2.0]);

    // The act is picked again after 4 seconds, and has cooled down 5 seconds after that
    for (seconds, is_cooling) in [(4.0, true), (4.0, true), (5.0, false)] {
        simulation.update(seconds, &mut situation, &world, true, &mut random);
        simulation.apply_live(&mut situation, &world);
        let input = situation.inputs().iter().find(|input| input.cooldown_act == Some(1)).unwrap();
        assert_eq!(input.boolean, is_cooling, "{seconds}");
        simulation.finished();
        if is_cooling {
            assert!(is_picked(&simulation.update(0.0, &mut situation, &world, true, &mut random)));
        }
    }
}

/// Without a character there is nobody to react: in the C# the viewer has no one then.
#[test]
fn nothing_reacts_without_a_scene() {
    let script = "
        function Old_Battle_Activate(ai, goal) goal:AddSubGoal(GOAL_COMMON_Wait, 1) end
        function Old_Battle_Interupt(ai, goal)
            ai:AddObserveSpecialEffectAttribute(TARGET_SELF, 5)
            return true
        end";
    let goal = Arc::new(LuaBattleGoal::read(&Arc::new(parse(script)), None).unwrap());
    let mut situation = LuaSituation::new(goal, Arc::default());
    let mut simulation = LuaSimulation::default();
    let mut interrupts = LuaInterrupts::default();
    let scene = ScriptedScene { distance: 1.0, target_angle_from_self: 0.0, self_angle_from_target: 0.0 };
    for (world, fired) in [(LuaWorld::default(), 0), (LuaWorld { scene: Some(&scene), npc: None }, 1)] {
        interrupts.sp_effect_activated(5);
        let actions = interrupts.update(&mut situation, &world, &mut simulation, 1.0, 1.0);
        assert_eq!(actions, vec![LuaSimAction::Idle; fired]);
        let kind = ("Damaged", None);
        let actions = interrupts.fire(kind, LuaFiredBy::Hand, &mut situation, &world, &mut simulation, 1.0, 1.0);
        assert_eq!(actions, vec![LuaSimAction::Idle; fired]);
        assert_eq!((interrupts.history().len(), interrupts.version()), (fired * 2, fired as u64 * 2));
    }
}

/// An edit makes a new situation, and what the user set stays where the script still asks the same.
#[test]
fn values_are_kept_after_an_edit() {
    let situation = |conditions: &str| {
        let script = format!(
            "function Old_Battle_Activate(ai, goal) {conditions} goal:AddSubGoal(GOAL_COMMON_Wait, 1) end
             function Late(ai) return ai:GetHpRate(TARGET_SELF) end"
        );
        let goal = LuaBattleGoal::read(&Arc::new(parse(script.as_str())), None).unwrap();
        LuaSituation::new(Arc::new(goal), Arc::default())
    };
    let role = |known: &str| format!("if ai:GetRole() == ROLE_A or ai:GetRole() == {known} then end ");
    let mut old = situation(&(role("ROLE_B") + "if Near then end if Far > 1 then end if ai:Gone() then end"));
    for input in old.inputs_mut() {
        (input.number, input.boolean) = (7.0, true);
        input.choice = input.choices.last().cloned();
    }

    // Near is a number now, and New wasn't there
    let mut new =
        situation(&("if New then end if Far > 5 then end if Near > 1 then end ".to_owned() + &role("ROLE_B")));
    new.keep_values_of(&old);
    let kept: Vec<_> =
        new.inputs().iter().map(|i| (i.key.as_str(), i.number, i.boolean, i.choice.as_deref())).collect();
    let expected = [
        ("New", 0.0, false, None),
        ("Far", 7.0, true, None),
        ("Near", 0.0, false, None),
        ("ai:GetRole()", 7.0, true, Some("ROLE_B")),
    ];
    assert_eq!(kept, expected);

    // A choice that isn't there any more leaves the first one, but "other" stays
    let mut new = situation(&role("ROLE_C"));
    new.keep_values_of(&old);
    assert_eq!(new.inputs()[0].choice.as_deref(), Some("ROLE_A"));
    old.inputs_mut()[0].choice = None;
    new.keep_values_of(&old);
    assert_eq!(new.inputs()[0].choice, None);
}

#[test]
fn numbers_and_names_match() {
    let [Numbers { numbers, names }]: [Numbers; 1] = fixture("numbers.json");
    for [bits, source, input] in numbers {
        let value = f64::from_bits(u64::from_str_radix(&bits, 16).unwrap());
        assert_eq!(format_number(value), source, "{value:?}");
        assert_eq!(format_input(value), input, "{value:?}");
    }
    for (name, expected) in names {
        assert_eq!(looks_like_constant(&name), expected, "{name}");
    }
}

/// A message's key and arguments give its English text with the application's localization file.
#[test]
fn messages_can_be_localized() {
    let file = "../../../src/Smithbox.Data/Assets/Localization/English/Lua-Editor.json";
    let file = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap();
    let file: serde_json::Value = serde_json::from_slice(&file).unwrap();
    let text = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
    let entries = file["Entries"].as_array().unwrap().iter();
    let texts: HashMap<_, _> = entries.map(|entry| (text(&entry["Key"]), text(&entry["Text"]))).collect();
    let localized = |key: &str, arguments: Vec<LuaArgument>| {
        let mut text = texts[key].clone();
        for (index, argument) in arguments.into_iter().enumerate() {
            let argument = match argument {
                LuaArgument::Text(text) => text,
                LuaArgument::Key(key) => texts[key].clone(),
            };
            text = text.replace(&format!("{{{index}}}"), &argument);
        }
        text
    };

    let messages = [
        LuaSimMessage::Cooldown { animation: "3000".into(), seconds: "7.5".into() },
        LuaSimMessage::CooldownAct { act: "2".into(), seconds: "10".into() },
        LuaSimMessage::Undecided("a < b".into()),
        LuaSimMessage::LoopSkipped("while"),
        LuaSimMessage::NoWeight,
        LuaSimMessage::Interrupted,
        LuaSimMessage::OffsetSpEffect { id: 5, slot: "spEffectID0".into() },
        LuaSimMessage::OffsetField("animIdOffset"),
    ];
    for message in messages {
        assert_eq!(localized(message.key(), message.arguments()), message.to_string());
    }
    let reasons = [
        LuaNoBattleGoal::Invalid,
        LuaNoBattleGoal::NoActivate,
        LuaNoBattleGoal::NoBattleActivate,
        LuaNoBattleGoal::NoActs,
        LuaNoBattleGoal::NoTable,
        LuaNoBattleGoal::NoEzopTable,
    ];
    for reason in reasons {
        assert_eq!(localized(reason.key(), Vec::new()), reason.to_string());
    }
    for fired_by in [LuaFiredBy::Hand, LuaFiredBy::TimeAct, LuaFiredBy::TargetSpEffect] {
        assert!(texts.contains_key(fired_by.key()), "{fired_by:?}");
    }
    let by_player = LuaFiredBy::Player("LUA_FirstPerson_Action_Attack");
    assert_eq!(localized(by_player.key(), by_player.arguments()), "by your Attack");

    // Only here, so it needs a text of its own
    assert!(!texts.contains_key(LuaSimMessage::TooMuch.key()));
}
