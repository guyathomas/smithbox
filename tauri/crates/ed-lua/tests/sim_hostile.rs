//! Scripts made to be hard on the evaluator. The C# hangs on some of them and ends with a stack overflow on others. Here a
//! run has an end, and says so.

use std::sync::Arc;
use std::time::{Duration, Instant};

use ed_lua::sim::{
    LuaBattleGoal, LuaInterrupts, LuaLibrary, LuaNote, LuaSimMessage, LuaSimulation, LuaSituation, LuaWorld,
};
use sb_lua::lua_lang::parse;

#[path = "sim/describe.rs"]
#[allow(dead_code)]
mod describe;

use describe::{ScriptedNpc, ScriptedScene};

/// Half of what the main thread has on Windows, for a debug build that needs several times what a release build does
const SMALL_STACK: usize = 512 * 1024;

/// For everything that can be asked about one script. Far more than it takes, as the machine may be busy.
const LIMIT: Duration = Duration::from_secs(60);

fn is_cut_off(notes: &[LuaNote]) -> bool {
    notes.iter().any(|note| note.message == LuaSimMessage::TooMuch)
}

/// What was cut off
#[derive(Debug, Default, PartialEq)]
struct Cut {
    activate: bool,
    interrupt: bool,
    steps: usize,
}

/// Everything an editor asks about a script, on a small stack
fn use_everything(source: String, library: String) -> Option<Cut> {
    let run = move || {
        let started = Instant::now();
        let cut = ask_everything(&source, &library);
        let start: String = source.chars().take(300).collect();
        assert!(started.elapsed() < LIMIT, "{:?}: {start}", started.elapsed());
        cut
    };
    std::thread::Builder::new().stack_size(SMALL_STACK).spawn(run).unwrap().join().unwrap()
}

fn ask_everything(source: &str, library: &str) -> Option<Cut> {
    let script = Arc::new(parse(source));
    let mut functions = LuaLibrary::default();
    functions.add(&Arc::new(parse(library)), true);
    let goal = Arc::new(LuaBattleGoal::read(&script, None).ok()?);
    for act in goal.acts.values() {
        act.animation_candidates();
    }
    for row in &goal.rows {
        goal.path(row);
    }

    let mut situation = LuaSituation::new(goal.clone(), Arc::new(functions));
    let scene = ScriptedScene { distance: 4.0, target_angle_from_self: 10.0, self_angle_from_target: 170.0 };
    let npc = ScriptedNpc(23);
    let mut cut = Cut::default();
    for world in [LuaWorld { scene: None, npc: None }, LuaWorld { scene: Some(&scene), npc: Some(&npc) }] {
        for live in [false, true] {
            situation.live = live;
            let evaluated = situation.evaluate(&world);
            cut.activate |= is_cut_off(&evaluated.notes);
            evaluated.percentages();
        }
        for &act in goal.acts.keys() {
            cut.steps = cut.steps.max(situation.plan_act(&world, act, 4.0).len());
        }
        situation.plan_function(&world, goal.after_function_node, 4.0, None);
        cut.interrupt |= is_cut_off(&situation.run_interrupt(&world, "Damaged", Some(5), 4.0).notes);
        let queries = situation.inputs().iter().map(|input| (input.scene_query, input.npc_query));
        for (scene, npc) in queries.take(20).collect::<Vec<_>>() {
            scene.map(|query| situation.scene_value(&world, query));
            npc.map(|query| situation.npc_value(&world, query));
        }
        let mut simulation = LuaSimulation::default();
        let mut interrupts = LuaInterrupts::default();
        simulation.start(&mut situation);
        for _ in 0..3 {
            simulation.update(1.0, &mut situation, &world, true, &mut || 0.5);
            simulation.finished();
            interrupts.sp_effect_activated(5);
            interrupts.update(&mut situation, &world, &mut simulation, 1.0, 4.0);
        }
    }
    Some(cut)
}

/// A battle goal with this in its functions, and before them
fn goal(before: &str, activate: &str, act: &str, interrupt: &str) -> String {
    format!(
        "{before}
        Goal.Activate = function (self, ai, goal)
            local w = {{}}
            local acts = {{}}
            local params = {{}}
            local dist = ai:GetDist(TARGET_ENE_0)
            w[1] = 10
            {activate}
            acts[1] = REGIST_FUNC(ai, goal, Act01)
            local after = REGIST_FUNC(ai, goal, After)
            Common_Battle_Activate(ai, goal, w, acts, after, params)
        end
        function Act01(ai, goal)
            local dist = ai:GetDist(TARGET_ENE_0)
            {act}
            goal:AddSubGoal(GOAL_COMMON_AttackTunableSpin, 10, 3000, TARGET_ENE_0, 999, 0, 0, 0, 0)
        end
        function After(ai, goal)
            {act}
        end
        Goal.Interrupt = function (self, ai, goal)
            local dist = ai:GetDist(TARGET_ENE_0)
            {interrupt}
            return true
        end"
    )
}

/// What these statements come to in each of a goal's functions
fn everywhere(before: &str, body: &str, library: &str) -> Cut {
    let found = use_everything(goal(before, body, body, body), library.into());
    found.expect("a battle goal")
}

const NOTHING: Cut = Cut { activate: false, interrupt: false, steps: 1 };

#[test]
fn a_plain_goal_is_not_cut_off() {
    assert_eq!(everywhere("", "local x = 1", ""), NOTHING);
}

/// Ways to put things inside each other: what comes before, in the middle and after, repeated for each level
#[test]
fn deep_nesting_ends() {
    let nestings = [
        ("x = ", "(", "1", ")"),
        ("x = ", "{", "1", "}"),
        ("x = ", "{a = ", "1", "}"),
        ("x = ", "{[", "1", "] = 1}"),
        ("x = ", "w[", "1", "]"),
        ("x = ", "f(", "1", ")"),
        ("x = ", "ai:GetDist(", "TARGET_ENE_0", ")"),
        ("x = ", "ai:GetRandam_Int(1, ", "1", ")"),
        ("x = ", "SetCoolTime(ai, goal, 3000, 5, ", "1", ", 1)"),
        ("x = ", "SetCoolTime(ai, goal, ", "1", ", 5, 1, 1)"),
        ("x = ", "f(ai, function() return ", "1", " end)"),
        ("x = ", "not ", "1", ""),
        ("x = ", "- ", "1", ""),
        ("x = ", "1 .. ", "1", ""),
        ("x = ", "2 ^ ", "2", ""),
        ("x = ", "1 + (", "1", ")"),
        ("x = ", "dist < 1 and (", "1", ")"),
        ("w[1] = ", "1 + (", "1", ")"),
        ("ai:SetStringIndexedNumber(\"a\", ", "(", "1", "))"),
        ("goal:AddSubGoal(GOAL_COMMON_Wait, ", "(1 + ", "1", ")"),
        ("arr:Add(", "EZOP_SetAct_A(ai, ", "1", ")"),
        ("", "if dist < 5 then ", "w[1] = 1", " end "),
        ("", "if dist > 5 then else ", "w[1] = 1", " end "),
        ("", "if dist > 5 then elseif dist < 9 then ", "w[1] = 1", " end "),
        ("", "if ai:GetHpRate(TARGET_SELF) < 5 then ", "w[1] = 1", " end "),
        ("", "do ", "w[1] = 1", " end "),
        ("", "while dist do ", "w[1] = 1", " end "),
        ("", "for i = 1, 2 do ", "w[1] = 1", " end "),
        ("", "repeat ", "w[1] = 1", " until dist "),
        ("", "local f = function() ", "w[1] = 1", " end "),
    ];
    for (start, open, middle, close) in nestings {
        for depth in [150, 1000, 9000] {
            // A call's bracket that the last closing doesn't have
            let end = if start.ends_with(", ") && !close.ends_with("))") || start.ends_with("Add(") { ")" } else { "" };
            let body = format!("{start}{}{middle}{}{end}", open.repeat(depth), close.repeat(depth));
            let body = if start.starts_with("ai:Set") { body.replace("))", ")") + ")" } else { body };
            let source = goal("", &body, &body, &body);
            // (a function in another counts twice for the parser, which refuses the deepest)
            let is_refused = !parse(source.as_str()).problems.is_empty();
            let found = use_everything(source, String::new());
            assert_eq!(found.is_none(), is_refused, "{start}{open} {depth}");
        }
    }
}

#[test]
fn deep_nesting_says_that_it_was_cut_off() {
    let deep = |open: &str, middle: &str, close: &str| format!("{}{middle}{}", open.repeat(1000), close.repeat(1000));
    let cut = everywhere("", &deep("if dist < 5 then ", "w[1] = 1", " end "), "");
    assert!(cut.activate && cut.interrupt, "{cut:?}");
    let cut = everywhere("", &format!("local x = {}", deep("- ", "1", "")), "");
    assert!(cut.activate && cut.interrupt, "{cut:?}");
}

/// What is inside each other in the syntax tree but not in the script: these have an answer however long they are
#[test]
fn long_chains_are_followed() {
    let bodies = [
        format!("local x = 0{} if x == 100000 then w[1] = 5 end", " + 1".repeat(100_000)),
        format!("local x = dist{}", " and dist".repeat(100_000)),
        format!("local x = a{}", ".b".repeat(5_000)),
        format!("local x = f{}", "(1)".repeat(100_000)),
        format!("if dist > 99 then w[1] = 0 {} end", "elseif dist > 98 then w[1] = 1 ".repeat(30_000)),
        "w[1] = 1 ".repeat(100_000),
        "local x = 1 ".repeat(50_000),
    ];
    for body in bodies {
        let start: String = body.chars().take(60).collect();
        assert_eq!(everywhere("", &body, ""), NOTHING, "{start}");
    }
}

/// Helpers that a scene answers, each calling the next one several times: in the C#, 10 of them are a million runs
#[test]
fn helpers_that_call_each_other_end() {
    let mut library = String::from("function Helper0(ai, goal, d) return ai:GetDist(TARGET_ENE_0) < d end\n");
    for level in 1..=40 {
        let call = format!("Helper{}(ai, goal, d)", level - 1);
        let calls = vec![call; 10].join(" or ");
        library += &format!("function Helper{level}(ai, goal, d) if {calls} then return true end return {calls} end\n");
    }
    for level in [3, 4, 5, 10, 40] {
        let once = everywhere("", &format!("if Helper{level}(ai, goal, 1) then w[1] = 1 end"), &library);
        assert_eq!(once, NOTHING, "{level}");
    }
    let often = format!("local x = {} 1", "Helper3(ai, goal, 1) or ".repeat(100));
    let cut = everywhere("", &often, &library);
    assert!(cut.activate && cut.interrupt, "{cut:?}");
    // Each of these is an input of its own, which the simulation asks the scene for
    let inputs: String = (0..1000).map(|n| format!("if Helper3(ai, goal, {n} - 1000) then w[1] = 1 end ")).collect();
    everywhere("", &inputs, &library);

    // They call themselves, and each other
    let library =
        "function A(ai, d) return B(ai, d) and A(ai, d) end function B(ai, d) return A(ai, d) or B(ai, d) end";
    assert_eq!(everywhere("", "if A(ai, B(ai, A(ai, 1))) then w[1] = 1 end", library), NOTHING);
    assert_eq!(everywhere(library, "if A(ai, B(ai, A(ai, 1))) then w[1] = 1 end", ""), NOTHING);
}

/// Functions of the script that each call the next one many times over
#[test]
fn plans_that_fan_out_end() {
    let mut before = String::new();
    for level in 0..6 {
        before += &format!("function F{level}(ai, goal) {} end\n", format!("F{}(ai, goal) ", level + 1).repeat(200));
    }
    before += "function F6(ai, goal) goal:AddSubGoal(GOAL_COMMON_Wait, 1) end";
    let body = "F0(ai, goal)";
    let cut = everywhere(&before, body, "");
    assert!(cut.interrupt, "{cut:?}");

    let body = "F3(ai, goal)";
    let cut = everywhere(&before, body, "");
    assert!(cut.steps >= 1, "{cut:?}");

    // They call themselves
    let before = "function F(ai, goal) goal:AddSubGoal(GOAL_COMMON_Wait, 1) G(ai, goal) G(ai, goal) end
        function G(ai, goal) goal:AddSubGoal(GOAL_COMMON_Wait, 1) F(ai, goal) F(ai, goal) end";
    let cut = everywhere(before, "F(ai, goal)", "");
    assert!(!cut.interrupt && cut.steps > 1, "{cut:?}");
}

/// Values that double with every statement
#[test]
fn growing_values_end() {
    let table = "local t = {} ".to_owned() + &"t = {t, t} ".repeat(20_000);
    assert_eq!(everywhere("", &table, ""), NOTHING);

    let mut library = String::from("function EZOP_SetAct_A(ai, t) ");
    library += &"t = {t, t} ".repeat(20_000);
    library += "return {EZOP_OPERATION.MOVE_APPROACH, 1, t, t} end";
    everywhere("", "arr:Add(EZOP_SetAct_A(ai, {1}))", &library);

    let names = format!("local x = SOME_TABLE{} ", ".abcdefgh".repeat(5_000)).repeat(20);
    everywhere("", &names, "");
}

/// Each of many statements has a long text, which is the key of an input or in a note
#[test]
fn long_texts_end() {
    let long = "1 + ".repeat(20_000) + "1";
    let call = format!("ai:IsInsideTarget(TARGET_ENE_0, AI_DIR_TYPE_F, {long})");
    everywhere("", &format!("if {call} then w[1] = 1 end ").repeat(20), "");
    let name = "x".repeat(100_000);
    everywhere("", &format!("local {name} = 1 ").repeat(20), "");
    let goal = "GOAL_".to_owned() + &"X".repeat(200_000);
    let fan: String = (0..4)
        .map(|level| format!("function F{level}(ai, goal) {} end\n", format!("F{}(ai, goal) ", level + 1).repeat(50)))
        .collect();
    let fan = format!("{fan} function F4(ai, goal) goal:AddSubGoal({goal}, 1, 2) end");
    everywhere(&fan, "F0(ai, goal)", "");
}

/// Many acts, inputs, conditions that contain each other, and SpEffects
#[test]
fn large_goals_end() {
    let conditions: String = (0..100_000)
        .map(|n| format!("if ai:HasSpecialEffectId(TARGET_SELF, {n}) then w[{}] = {n} end ", n % 50))
        .collect();
    assert_eq!(everywhere("", &conditions, ""), NOTHING);

    // Each of these stands for what is behind it as well
    let locals: String = (0..3000).map(|n| format!("local a{} = a{n} + ai:GetHpRate({n}) ", n + 1)).collect();
    everywhere("", &format!("local a0 = 0 {locals} if a3000 > 1 then w[1] = 1 end"), "");

    let nested = "if dist < 1 then w[1] = 1 ".repeat(150) + &"end ".repeat(150);
    everywhere("", &nested.repeat(50), "");

    let globals: String = (0..5000).map(|n| format!("local effect{n} = {n} ")).collect();
    let uses: String = (0..5000).map(|n| format!("ai:HasSpecialEffectId(TARGET_SELF, effect{}) ", n % 7)).collect();
    everywhere(&globals, &uses.replace(") ai", ") local z = ai").replacen("ai", "local z = ai", 1), "");
}

/// Numbers that don't fit what they are used as
#[test]
fn numbers_out_of_range() {
    for number in ["1e300", "-1e300", "1e10", "2147483648", "-2147483649", "0/0", "1/0", "-1/0", "9223372036854775808"]
    {
        let body = format!(
            "w[{number}] = {number} w[1] = {number} local x = {number} if x == x then w[2] = -x end
            goal:AddSubGoal(GOAL_COMMON_AttackTunableSpin, {number}, {number}, TARGET_ENE_0, {number})
            goal:AddSubGoal(GOAL_COMMON_StepSafety, {number}, {number}, x, -x, x)
            goal:AddSubGoal(GOAL_COMMON_ApproachTarget, {number}, TARGET_ENE_0, {number}, TARGET_SELF, false, -1)
            local y = ai:GetRandam_Int({number}, {number}) local z = ai:GetRandam_Float(- {number}, x)
            w[1] = SetCoolTime(ai, goal, {number}, {number}, {number}, {number})
            if ai:HasSpecialEffectId(TARGET_SELF, {number}) then w[1] = {number} end
            ai:AddObserveSpecialEffectAttribute(TARGET_SELF, {number})"
        );
        everywhere("", &body, "");
    }
}
