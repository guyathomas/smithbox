use super::*;
use ed_havok::{
    behavior_core::{is_modifier, is_state},
    doc_model::Step,
};
use ops::Placement;
use sb_havok::reflection::TypeKind;
use std::collections::HashSet;

pub(super) fn link_behavior_node(c: &ToolCall) -> ToolResult<Value> {
    edit(
        c,
        "Link behavior node",
        false,
        |_, g, op| {
            let parent = g.refs.find(c.text("parent"))?;
            let child = g.refs.find(c.text("child"))?;
            let data = g.doc.document();
            let field = c.text("field").trim();
            let at = havok::resolve(data, parent, field)?;
            let at = match at.split_last() {
                Some((list, Step::Item(_))) => list,
                _ => at,
            };
            let ty = at.ty(data).ok_or_else(|| ToolError::new("The field has no type."))?;
            let count = at.items(data).map(|items| items.len());
            let element = if count.is_some() { ty.inherited_sub_type() } else { Some(ty) };
            let Some(pointer) = element.filter(|ty| ty.kind() == TypeKind::Pointer) else {
                return Err(ToolError::new(format!("{field} is a value field; use set_behavior_node_fields.")));
            };
            let Some(id) = child.place.as_object() else {
                return Err(ToolError::new("An embedded record cannot be linked to another parent."));
            };
            if let Some(wanted) = pointer.inherited_sub_type() {
                let valid = child.place.record(data).is_some_and(|rec| rec.ty().is_a(&wanted.identity));
                if !valid {
                    return Err(ToolError::new(format!(
                        "{field} holds {}; '{}' is a {}.",
                        wanted.identity, child.key, child.class
                    )));
                }
            }
            let canonical = at
                .split_last()
                .and_then(|(_, step)| {
                    let Step::Field(index) = step else { return None };
                    let record = parent.place.record(data)?;
                    Some(ed_havok::doc_model::class_of(record.ty()).field_name(index as usize))
                })
                .ok_or_else(|| ToolError::new("The field was removed."))?;
            let mut result = json!({"parent":parent.key,"field":canonical,"child":child.key});
            if let Some(count) = count {
                let index = usize::try_from(c.integer("index")).unwrap_or(count).min(count);
                op.run(|o| o.draft.insert(&at, index, Some(id))).map_err(refused)?;
                result["index"] = index.into();
            } else {
                if let Some(previous) = at.target(data) {
                    result["replaced"] = g.behavior().label(&previous).into()
                }
                op.run(|o| o.draft.set(&at, Some(id))).map_err(refused)?;
            }
            Ok(result)
        },
        |_, result| result,
    )
}

pub(super) fn unlink_behavior_node(c: &ToolCall) -> ToolResult<Value> {
    edit(
        c,
        "Unlink behavior node",
        false,
        |_, g, op| {
            let parent = g.node(c.text("parent"))?;
            let child = g.refs.find(c.text("child"))?;
            op.run(|o| o.unlink(&parent, &child.place)).map_err(refused)?;
            Ok((parent, child.place.clone(), child.key.clone()))
        },
        |g, (parent, child, key)| json!({"parent":g.reference(&parent),"unlinked":key,"stillInFile":g.symbols.contains(&child)}),
    )
}

pub(super) fn delete_behavior_objects(c: &ToolCall) -> ToolResult<Value> {
    edit(
        c,
        "Delete behavior objects",
        false,
        |_, g, op| {
            let nodes = c
                .value("nodes")
                .as_array()
                .filter(|v| !v.is_empty())
                .ok_or_else(|| ToolError::new("No objects given."))?;
            let mut seen = HashSet::new();
            let mut targets = Vec::new();
            let mut generators = Vec::new();
            let mut others = Vec::new();
            let b = g.behavior();
            for name in nodes {
                let node = g.refs.find(name.as_str().unwrap_or_default())?;
                let record = b.record(&node.place).ok_or_else(|| ToolError::new("An object was removed."))?;
                let transition = node.class.contains("TransitionInfo");
                let place = if transition || is_modifier(record) {
                    others.push((node.place.clone(), transition));
                    &node.place
                } else {
                    let generator = if is_state(record) {
                        let held = node.place.target_in(b.document, "generator").filter(
                            |p| matches!(b.placements(p).as_slice(),[Placement::State{state,..}] if *state==node.place),
                        );
                        held.ok_or_else(||ToolError::new(format!("'{}': its generator is also used elsewhere, so delete it by its generator to remove it from every placement.",node.key)))?
                    } else {
                        node.place.clone()
                    };
                    generators.push(generator);
                    generators.last().expect("just inserted")
                };
                if !seen.insert(place.clone()) {
                    return Err(ToolError::new(format!("Duplicate deletion of '{}'.", node.key)));
                }
                targets.push(node.key.clone());
            }
            if !generators.is_empty() {
                op.run(|o| o.delete_generators(&generators)).map_err(refused)?
            }
            for (place, transition) in others {
                let current =
                    op.now(&place).ok_or_else(|| ToolError::new("The same operation already removes this object."))?;
                op.run(|o| if transition { o.delete_transition(&current) } else { o.delete_modifier(&current) })
                    .map_err(refused)?;
            }
            Ok(targets)
        },
        |_, deleted| json!({"deleted":deleted}),
    )
}
