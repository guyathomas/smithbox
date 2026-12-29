use super::*;

impl Graph<'_> {
    pub(super) fn state(&self, text: &str) -> ToolResult<Place> {
        let n = self.refs.find(text)?;
        if !matches!(n.class, "StateInfo" | "hkbStateMachineStateInfo") {
            return Err(ToolError::new(format!("'{text}' is a {}, not a state.", n.class)));
        }
        Ok(n.place.clone())
    }

    pub(super) fn machine_of(&self, state: &Place) -> ToolResult<Place> {
        let b = self.behavior();
        self.symbols
            .parents(state)
            .find(|p| b.class_name(p) == "hkbStateMachine")
            .cloned()
            .ok_or_else(|| ToolError::new(format!("{} is not in a state machine.", b.label(state))))
    }

    pub(super) fn machine(&self, text: &str) -> ToolResult<Place> {
        let n = self.refs.find(text)?;
        if n.class != "hkbStateMachine" {
            return Err(ToolError::new(format!("'{text}' is a {}, not a state machine.", n.class)));
        }
        Ok(n.place.clone())
    }

    fn state_id(&self, machine: &Place, name: Option<&str>) -> ToolResult<i32> {
        let text = name.ok_or_else(|| ToolError::new("toState is required (a state ID or name)."))?;
        let b = self.behavior();
        if let Ok(id) = text.parse::<i32>() {
            return b
                .state(machine, id)
                .map(|_| id)
                .ok_or_else(|| ToolError::new(format!("The state machine has no state with ID {id}.")));
        }
        b.state_names(machine)
            .find(|(_, n)| n.eq_ignore_ascii_case(text))
            .map(|(id, _)| id)
            .ok_or_else(|| ToolError::new(format!("The state machine has no state named '{text}'.")))
    }
}

pub(super) fn new_behavior_action(c: &ToolCall) -> ToolResult<Value> {
    let animation = c.long("animId");
    let wildcard = c.flag("addWildcard").unwrap_or(true);
    edit(
        c,
        "New behavior action",
        true,
        |_, g, op| {
            let template = c.text("template");
            let b = g.behavior();
            let state = b
                .template_state(&g.node(template)?)
                .ok_or_else(|| ToolError::new(format!("'{template}' is not a state or inside one.")))?;
            let event = wildcard.then(|| g.event(c, true)).transpose()?;
            let others = b.count_selectors(animation);
            let new = ops::NewAction {
                state_name: c.text("stateName"),
                selector_name: c.text("selectorName"),
                animation,
                event,
            };
            let selector = op.run(|o| o.new_action(&state, &new)).map_err(refused)?;
            Ok((selector, event, others))
        },
        |g, (selector, event, others)| {
            let b = g.behavior();
            let state = b.template_state(&selector);
            let clips = selector
                .targets_in(b.document, "generators")
                .into_iter()
                .flatten()
                .filter(|p| b.class_name(p) == "hkbClipGenerator")
                .map(|p| json!({"clip":g.reference(&p),"animation":b.text(&p,"animationName")}))
                .collect::<Vec<_>>();
            let mut note = String::new();
            if others > 0 {
                note.push_str(&format!("{others} other selector(s) already use animation ID {animation}. "))
            }
            if wildcard {
                note.push_str("The action script must raise the event for the game to enter the state. ")
            }
            note.push_str(
                "The animations themselves (hkx in the anibnd, and their time acts) must exist for the clips to play.",
            );
            json!({"state":state.as_ref().map(|p|g.reference(p)),"stateId":state.as_ref().map(|p|b.int(p,"stateId")),
          "selector":g.reference(&selector),"clips":clips,"event":event.and_then(|e|g.event_name(e)),"note":note})
        },
    )
}

pub(super) fn clone_behavior_state(c: &ToolCall) -> ToolResult<Value> {
    edit(
        c,
        "Clone behavior state",
        false,
        |_, g, op| {
            let state = g.state(c.text("state"))?;
            let machine = g.machine_of(&state)?;
            let copy = op
                .run(|o| o.clone_state(&machine, &state, c.text("name").trim(), c.flag("copyShared").unwrap_or(false)))
                .map_err(refused)?;
            Ok((machine, copy))
        },
        |g, (machine, copy)| json!({"state":g.reference(&copy),"stateId":g.behavior().int(&copy,"stateId"),"machine":g.reference(&machine)}),
    )
}

pub(super) fn add_behavior_transition(c: &ToolCall) -> ToolResult<Value> {
    edit(
        c,
        "Add behavior transition",
        false,
        |_, g, op| {
            let from = c.trimmed("fromState").map(|s| g.state(s)).transpose()?;
            let mut owner = from.as_ref().map(|s| g.machine_of(s)).transpose()?;
            if let Some(name) = c.trimmed("stateMachine") {
                let machine = g.machine(name)?;
                if owner.is_some_and(|m| m != machine) {
                    return Err(ToolError::new(format!("'{}' is not a state of '{name}'.", c.text("fromState"))));
                }
                owner = Some(machine);
            }
            let machine = owner.ok_or_else(|| ToolError::new("Give stateMachine (for a wildcard) or fromState."))?;
            let event = g.event(c, false)?;
            let to = g.state_id(&machine, c.trimmed("toState"))?;
            op.run(|o| o.add_transition(&machine, from.as_ref(), event, to)).map_err(refused)?;
            Ok((machine, from, to, event))
        },
        |g, (machine, from, to, event)| {
            json!({"machine":g.reference(&machine),
          "from":from.as_ref().map_or_else(||"wildcard".to_owned(),|p|g.reference(p)),
          "toStateId":to,"toState":g.behavior().state_name(&machine,to),"event":g.event_name(event)})
        },
    )
}
