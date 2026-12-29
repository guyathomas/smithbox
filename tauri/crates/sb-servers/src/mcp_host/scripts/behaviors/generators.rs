use super::*;
use ops::Placement;

fn placement(p: &Project, g: &Graph, node: &Place, number: i32) -> ToolResult<Placement> {
    let b = g.behavior();
    let all = b.placements(node);
    if all.is_empty() {
        return Err(ToolError::new(format!("{} isn't held anywhere it can be copied to.", g.reference(node))));
    }
    let words = p.shared.get::<Localization>();
    let show = || {
        all.iter()
            .enumerate()
            .map(|(i, place)| format!("{i}: {}", place.text(b, &words)))
            .collect::<Vec<_>>()
            .join("; ")
    };
    let Some(at) = all.get(number as usize) else {
        return Err(ToolError::new(format!("placement must be 0 to {}: {}", all.len() - 1, show())));
    };
    if matches!(at, Placement::Unsupported { .. }) {
        let others = if all.len() > 1 { format!(" Other places: {}", show()) } else { String::new() };
        return Err(ToolError::new(format!("It can't be copied there: {}{others}", at.text(b, &words))));
    }
    Ok(at.clone())
}

pub(super) fn duplicate_behavior_generator(c: &ToolCall) -> ToolResult<Value> {
    let animation = c.value("animId").as_i64();
    edit(
        c,
        "Duplicate behavior generator",
        animation.is_some(),
        |p, g, op| {
            let node = g.node(c.text("node"))?;
            let holder = placement(p, g, &node, c.integer("placement"))?;
            let new = ops::Duplicate {
                name: c.text("name").trim(),
                state_name: c.text("stateName").trim(),
                copy_shared: c.flag("copyShared").unwrap_or(false),
                animation,
                category: None,
            };
            let copy = op.run(|o| o.duplicate(&node, &holder, &new)).map_err(refused)?;
            let list = if let Placement::List { selector, .. } = holder { Some(selector) } else { None };
            Ok((copy, list))
        },
        |g, (copy, list)| {
            let b = g.behavior();
            let state = if list.is_some() { None } else { b.template_state(&copy) };
            json!({"copy":g.reference(&copy),"placedIn":list.as_ref().or(state.as_ref()).map(|p|g.reference(p)),
          "stateId":state.as_ref().map(|p|b.int(p,"stateId"))})
        },
    )
}

pub(super) fn add_behavior_clip(c: &ToolCall) -> ToolResult<Value> {
    edit(
        c,
        "Add behavior clip",
        true,
        |_, g, op| {
            let sel = g.refs.find(c.text("selector"))?;
            if sel.class != "CustomManualSelectorGenerator" {
                return Err(ToolError::new(format!(
                    "'{}' is a {}, not a CustomManualSelectorGenerator.",
                    sel.key, sel.class
                )));
            }
            let template = c.trimmed("template").map(|s| g.refs.find(s)).transpose()?;
            if let Some(bad) = template.filter(|n| n.class != "hkbClipGenerator") {
                return Err(ToolError::new(format!("'{}' is a {}, not a clip.", bad.key, bad.class)));
            }
            let selector = sel.place.clone();
            let category = c.value("category").as_i64().unwrap_or_else(|| g.behavior().free_category(&selector));
            let clip = op.run(|o| o.add_animation(&selector, category, template.map(|n| &n.place))).map_err(refused)?;
            Ok((clip, selector, category))
        },
        |g, (clip, selector, category)| {
            json!({"clip":g.reference(&clip),"animation":g.behavior().text(&clip,"animationName"),
        "category":category,"selector":g.reference(&selector)})
        },
    )
}

pub(super) fn add_behavior_modifier(c: &ToolCall) -> ToolResult<Value> {
    edit(
        c,
        "Add behavior modifier",
        false,
        |_, g, op| {
            let list = g.refs.find(c.text("modifierList"))?;
            let b = g.behavior();
            if list.place.field(b.document, "modifiers").and_then(|at| at.items(b.document)).is_none() {
                return Err(ToolError::new(format!("'{}' is a {}, not a modifier list.", list.key, list.class)));
            }
            let name = c.trimmed("template").ok_or_else(|| ToolError::new("A template is required."))?;
            let templates = b.modifier_templates();
            let found = templates.iter().find(|p| b.class_name(p).eq_ignore_ascii_case(name));
            let template = match found {
                Some(p) => *p,
                None => &g.refs.find(name)?.place,
            };
            if !b.record(template).is_some_and(ed_havok::behavior_core::is_modifier) {
                let classes = templates.iter().map(|p| b.class_name(p)).collect::<Vec<_>>().join(", ");
                return Err(ToolError::new(format!(
                    "'{name}' is not a modifier. Modifier classes in this file: {classes}."
                )));
            }
            let made = op.run(|o| o.add_modifier(&list.place, template)).map_err(refused)?;
            Ok((made, list.place.clone()))
        },
        |g, (modifier, list)| json!({"modifier":g.reference(&modifier),"class":g.behavior().class_name(&modifier),"list":g.reference(&list)}),
    )
}

pub(super) fn bind_behavior_variable(c: &ToolCall) -> ToolResult<Value> {
    edit(
        c,
        "Bind behavior variable",
        false,
        |_, g, op| {
            let node = g.refs.find(c.text("node"))?;
            let b = g.behavior();
            let name = c.text("field").trim();
            let members = b.bindable_members(&node.place).collect::<Vec<_>>();
            let member = members.iter().find(|m| m.name.eq_ignore_ascii_case(name)).ok_or_else(|| {
                let known = members.iter().map(|m| m.name).collect::<Vec<_>>().join(", ");
                ToolError::new(format!("{} has no bindable field '{name}'. Bindable: {known}.", node.class))
            })?;
            let index = g.index(c.text("variable"), IndexRole::Variable)?;
            let note = b
                .variable_type(index)
                .filter(|&t| !member.suits(t))
                .map(|t| format!("The variable is {t}, which may not suit a {} field.", member.type_name()));
            op.run(|o| o.bind_variable(&node.place, member, index)).map_err(refused)?;
            Ok(json!({"node":node.key,"field":member.name,"variable":b.variable_name(index),"note":note}))
        },
        |_, response| response,
    )
}
