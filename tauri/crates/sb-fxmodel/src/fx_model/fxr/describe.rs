//! The items as every format has them.

use super::values::View;
use super::{state_map, FxrEffect, PROXY_ACTION, PROXY_NODE};
use crate::fx_model::modifiers::modifier_name;
use crate::fx_model::{
    ConfigIds, FxAction, FxActionRole, FxConfig, FxConfigKind, FxExpression, FxExpressionKind, FxItemKind, FxNode,
    FxNodeKind, FxState, FxTransition, ItemId,
};
use sb_fx::fxr3::{FxrAction, FxrConfig, FxrCurve, FxrModifier, FxrNode, FxrOperand, FxrProperty, FxrStateCondition};

impl FxrEffect {
    /// The ids of the effects that the proxies play, in the order of the tree.
    pub(in crate::fx_model) fn proxied_effects(&self) -> impl Iterator<Item = i32> + '_ {
        self.fxr.root.walk().filter(|node| node.r#type == PROXY_NODE).map(proxied_effect)
    }

    pub(super) fn view<'a>(&'a self, action: &'a FxrAction) -> View<'a, &'a FxrAction> {
        View::new(&self.schema, action, self.game, self.fxr.component_bounds_from_last)
    }

    pub(super) fn describe_state(&self, id: ItemId) -> Option<FxState> {
        let index = self.place_of(id, FxItemKind::State)?.index;
        let exits = self.states.get(index)?.exits.iter().zip(&self.fxr.states.get(index)?.conditions);
        let transitions = exits.map(|(&id, condition)| describe_exit(id, condition)).collect();
        Some(FxState { id, index, transitions, actions: Vec::new() })
    }

    pub(super) fn describe_node(&self, id: ItemId) -> Option<FxNode> {
        let (node, ids) = self.find_node(id)?;
        let configs = node.configs.iter().zip(&ids.configs).map(|(config, ids)| self.describe_config(config, ids));
        Some(FxNode {
            id,
            kind: node_kind(node.r#type),
            type_id: node.r#type.into(),
            children: ids.children.iter().map(|child| child.id).collect(),
            actions: ids.actions.clone(),
            configs: Some(configs.collect()),
            state_config_map: state_map(node).map(<[i32]>::to_vec),
            target_effect: (node.r#type == PROXY_NODE).then(|| proxied_effect(node)),
            states: None,
            resource_lists: Vec::new(),
        })
    }

    pub(super) fn describe_config(&self, config: &FxrConfig, ids: &ConfigIds) -> FxConfig {
        FxConfig {
            id: ids.id,
            kind: config_kind(config.r#type),
            type_id: config.r#type.into(),
            actions: ids.actions.clone(),
            slot_types: self.slot_types(config.r#type.into()),
        }
    }

    /// The table's slots, without those at the end that the game has no actions for.
    fn slot_types(&self, config_type: i32) -> Option<Vec<Vec<i32>>> {
        let slots = self.schema.config_slots.get(&config_type)?;
        let is_used = |types: &Vec<i32>| types.iter().any(|&t| self.schema.layout(t, self.game).is_some());
        let count = slots.iter().rposition(is_used).map_or(0, |last| last + 1);
        Some(slots.iter().take(count).cloned().collect())
    }

    pub(super) fn describe_action(&self, id: ItemId) -> Option<FxAction> {
        let action = self.action(id)?;
        let view = self.view(action);
        let definition = view.definition();
        Some(FxAction {
            id,
            type_id: action.r#type.into(),
            name: definition.map(|d| d.name.clone()),
            slot: definition.and_then(|d| d.slot.clone()),
            is_appearance: definition.is_some_and(|d| d.is_appearance),
            description: definition.and_then(|d| d.description.clone()),
            has_layout: view.layout().is_some(),
            is_typed: view.is_typed(),
            calls: Vec::new(),
            target_effect: None,
            role: FxActionRole::Action,
        })
    }

    pub(super) fn describe_details(&self, id: ItemId) -> Vec<(String, String)> {
        if let Some(exit) = self.exit(id) {
            return exit_details(exit);
        }
        if id == self.nodes.id {
            return vec![("Header".into(), format!("{:?} {}", self.fxr.version, self.fxr.minor))];
        }
        let Some(action) = self.action(id) else { return Vec::new() };
        let mut details = vec![("Header".into(), format!("{} {} {}", action.unk02, action.unk03, action.unk04))];
        let view = self.view(action);
        for (i, place) in view.places().enumerate() {
            let Some(property) = view.property(&place) else { continue };
            if !is_curve(property) {
                details.push((format!("{i} {place}/Stored"), property_text(property)));
            }
            if !property.modifiers.is_empty() {
                let modifiers: Vec<String> =
                    property.modifiers.iter().map(|modifier| modifier_text(modifier)).collect();
                details.push((format!("{i} {place}/Modifiers"), modifiers.join(" ")));
            }
        }
        details
    }
}

fn node_kind(r#type: i16) -> FxNodeKind {
    match r#type {
        2000 => FxNodeKind::Root,
        PROXY_NODE => FxNodeKind::Proxy,
        2002 => FxNodeKind::LevelsOfDetail,
        2200 => FxNodeKind::Basic,
        2202 => FxNodeKind::NodeEmitter,
        _ => FxNodeKind::Unknown,
    }
}

fn config_kind(r#type: i16) -> FxConfigKind {
    match r#type {
        1002 => FxConfigKind::LevelsOfDetail,
        1004 => FxConfigKind::Basic,
        1005 => FxConfigKind::NodeEmitter,
        _ => FxConfigKind::Unknown,
    }
}

/// The id of the effect that a node plays, or -1.
fn proxied_effect(node: &FxrNode) -> i32 {
    let action = node.actions.iter().find(|action| action.r#type == PROXY_ACTION);
    action.and_then(|action| action.fields1.first()).map_or(-1, |&word| word as i32)
}

pub(super) fn describe_exit(id: ItemId, exit: &FxrStateCondition) -> FxTransition {
    let operator = match exit.operator {
        0 => "==",
        1 => "!=",
        2 => "<",
        3 => "<=",
        _ => "?",
    };
    let condition = FxExpression {
        operator: Some(operator),
        operands: vec![describe_operand(&exit.left), describe_operand(&exit.right)],
        ..expression(FxExpressionKind::Compare, exit.operator.into())
    };
    FxTransition { id, target_state: exit.target_state, condition, is_editable: false }
}

fn describe_operand(operand: &FxrOperand) -> FxExpression {
    match operand.r#type {
        -4 => FxExpression {
            value: operand.has_value.then(|| operand.float_value().into()),
            ..expression(FxExpressionKind::Constant, -4)
        },
        -3 => expression(FxExpressionKind::External, if operand.has_value { operand.int_value() } else { 0 }),
        -1 => expression(FxExpressionKind::StateTime, -1),
        other => expression(FxExpressionKind::Unknown, other.into()),
    }
}

fn expression(kind: FxExpressionKind, index: i32) -> FxExpression {
    FxExpression { kind, operator: None, value: None, index, operands: Vec::new(), operators: &[], is_editable: false }
}

fn exit_details(exit: &FxrStateCondition) -> Vec<(String, String)> {
    let mut details = vec![("Unknown".into(), exit.unk1.to_string())];
    // The comparison writes every negative one as the end
    if exit.target_state < -1 {
        details.push(("Target".into(), exit.target_state.to_string()));
    }
    for (name, operand) in [("Left", &exit.left), ("Right", &exit.right)] {
        // What the text of the condition doesn't tell
        let text = match (operand.r#type, operand.has_value) {
            (-3, false) => "(none)".into(),
            (-4 | -3, _) | (_, false) => continue,
            _ => operand.raw_value.to_string(),
        };
        details.push((name.into(), text));
    }
    details
}

/// Whether the curve that is shown of a property has all that it stores.
fn is_curve(property: &FxrProperty) -> bool {
    let mut stored = FxrProperty::default();
    let encoded = FxrCurve::decode(property).and_then(|mut curve| curve.encode_into(&mut stored, false));
    encoded.is_ok() && stored.fields == property.fields
}

fn modifier_text(modifier: &FxrModifier) -> String {
    let name = modifier_name(modifier.modifier_type());
    let mut text = format!("{name} {}:{}", modifier.value_type().components(), words_text(&modifier.fields));
    for property in &modifier.properties {
        text += &format!(" ({})", property_text(property));
    }
    text
}

/// What is stored, since a modifier's own properties can't be shown as curves of the action.
fn property_text(property: &FxrProperty) -> String {
    let is_loop = if property.r#loop { " loop" } else { "" };
    let components = property.value_type.components();
    format!("{:?}{is_loop} {components}:{}", property.function, words_text(&property.fields))
}

fn words_text(words: &[u32]) -> String {
    words.iter().map(u32::to_string).collect::<Vec<_>>().join(",")
}
