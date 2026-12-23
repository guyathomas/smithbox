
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
    let mut new = situation(&("if New then end if Far > 5 then end if Near > 1 then end ".to_owned() + &role("ROLE_B")));
    new.keep_values_of(&old);
    let kept: Vec<_> = new.inputs().iter().map(|i| (i.key.as_str(), i.number, i.boolean, i.choice.as_deref())).collect();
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
