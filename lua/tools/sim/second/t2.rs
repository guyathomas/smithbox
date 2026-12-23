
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
    let mut fire =
        |kind, simulation: &mut LuaSimulation, situation: &mut LuaSituation| {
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
