//! What the edits of FXR3 effects are made of: paths, state maps, proxies, and what is wrong with a node.

use sb_fx::fxr3::{
    Fxr, FxrAction, FxrActionView, FxrConfig, FxrCurve, FxrGame, FxrNode, FxrOperand, FxrSchema, FxrState,
    FxrStateCondition, FxrValueKind,
};
use sb_fxmodel::fx_runtime::config_index;
use sb_project::vfs::Text;

pub const ROOT: i16 = 2000;
pub const PROXY: i16 = 2001;
pub const LEVELS_OF_DETAIL: i16 = 2002;
pub const BASIC: i16 = 2200;
pub const EMITTER: i16 = 2202;

pub const PROXY_ACTION: i16 = 132;
pub const STATE_MAP_ACTION: i16 = 199;

/// `f000300020`
pub fn effect_name(id: i32) -> String {
    let sign = if id < 0 { "-" } else { "" };
    format!("f{sign}{:09}", id.unsigned_abs())
}

// ---- Paths ----

/// The nodes in the order of [`FxrNode::walk`] with their paths: the child indices from the root, `0/2/1`, and nothing
/// for the root.
pub fn paths(root: &FxrNode) -> Vec<(String, &FxrNode)> {
    let mut nodes = Vec::new();
    let mut stack = vec![(String::new(), root)];
    while let Some((path, node)) = stack.pop() {
        for (index, child) in node.children.iter().enumerate().rev() {
            let child_path = if path.is_empty() { index.to_string() } else { format!("{path}/{index}") };
            stack.push((child_path, child));
        }
        nodes.push((path, node));
    }
    nodes
}

// ---- State maps ----

/// The index of the config that each state uses.
pub fn state_map(node: &FxrNode) -> Option<&[i32]> {
    let action = node.actions.iter().find(|action| action.r#type == STATE_MAP_ACTION)?;
    Some(action.section10s.first().map_or(&[], Vec::as_slice))
}

fn state_map_mut(node: &mut FxrNode) -> Option<&mut Vec<i32>> {
    node.actions.iter_mut().find(|action| action.r#type == STATE_MAP_ACTION)?.section10s.first_mut()
}

/// Gives every state map in a branch as many entries as there are states. New ones are like the first, which is what a
/// missing one means. Says how many maps changed.
pub fn fit_state_maps(branch: &mut FxrNode, states: usize) -> usize {
    let mut changed = 0;
    branch.walk_mut(&mut |node| {
        let Some(map) = state_map_mut(node).filter(|map| states > 0 && map.len() != states) else { return };
        let first = map.first().copied().unwrap_or(0);
        map.resize(states, first);
        changed += 1;
    });
    changed
}

/// The contents of a state map with which a state uses a config.
pub fn with_state_config(state_map: &FxrAction, state: usize, config: i32) -> FxrAction {
    let mut action = state_map.clone();
    if action.section10s.is_empty() {
        action.section10s.push(Vec::new());
    }
    let map = &mut action.section10s[0];
    if map.len() <= state {
        map.resize(state + 1, map.first().copied().unwrap_or(0));
    }
    map[state] = config;
    action
}

/// Ends the effect after a second in the state.
pub fn new_exit() -> FxrStateCondition {
    let mut second = FxrOperand { r#type: -4, has_value: true, ..FxrOperand::default() };
    second.set_float_value(1.0);
    FxrStateCondition { operator: 3, unk1: 2, target_state: -1, left: second, right: FxrOperand::default() }
}

// ---- Proxies ----

/// The effect that a Proxy node starts. `None` if it isn't one, or has none.
pub fn target(node: &FxrNode) -> Option<i32> {
    let action = node.actions.iter().find(|action| action.r#type == PROXY_ACTION)?;
    action.fields1.first().filter(|_| node.r#type == PROXY).map(|&id| id as i32)
}

/// A Proxy node as the games have them.
pub fn make_proxy(id: i32) -> FxrNode {
    let action =
        FxrAction { r#type: PROXY_ACTION, unk02: 1, unk03: 0, fields1: vec![id as u32], ..FxrAction::default() };
    FxrNode { r#type: PROXY, actions: vec![action], ..FxrNode::default() }
}

/// Why the nodes of the effect that a Proxy node starts can't go into its parent. An emitter picks among its children,
/// and of Levels of Detail each child is a level.
pub fn inline_refusal(parent: Option<&FxrNode>) -> Option<&'static str> {
    match parent.map(|node| node.r#type) {
        None => Some("root"),
        Some(EMITTER) => Some("emitter"),
        Some(LEVELS_OF_DETAIL) => Some("lod"),
        Some(_) => None,
    }
}

fn is_same_state(a: &FxrState, b: &FxrState) -> bool {
    let operand = |a: &FxrOperand, b: &FxrOperand| a.r#type == b.r#type && a.raw_value == b.raw_value;
    a.conditions.len() == b.conditions.len()
        && a.conditions.iter().zip(&b.conditions).all(|(a, b)| {
            a.operator == b.operator
                && a.target_state == b.target_state
                && operand(&a.left, &b.left)
                && operand(&a.right, &b.right)
        })
}

fn are_same_actions(a: &[FxrAction], b: &[FxrAction]) -> bool {
    let is_same = |(a, b): (&FxrAction, &FxrAction)| {
        a.r#type == b.r#type
            && a.fields1 == b.fields1
            && a.fields2 == b.fields2
            && a.properties1.len() == b.properties1.len()
            && a.properties2.len() == b.properties2.len()
    };
    a.len() == b.len() && a.iter().zip(b).all(is_same)
}

/// What would play differently if the nodes of an effect were in the one that starts it. The texts are
/// `FX_EffectTree_Proxy_Diff_<code>`.
pub fn inline_differences(host: &Fxr, target: &Fxr) -> Vec<&'static str> {
    let mut codes = Vec::new();
    if target.states.len() > 1 {
        codes.push("target-states");
    }
    if let (Some(a), Some(b)) = (target.states.first(), host.states.first()) {
        if !is_same_state(a, b) {
            codes.push("target-conditions");
        }
    }
    if !are_same_actions(&target.root.actions, &host.root.actions) {
        codes.push("root-actions");
    }
    codes
}

/// Copies of the nodes of an effect. In every state of the host they use the config that they have in the first state
/// of their own effect.
pub fn inline_nodes(target: &Fxr, host_states: usize) -> Vec<FxrNode> {
    let mut nodes: Vec<_> = target.root.children.iter().map(FxrNode::as_new).collect();
    for node in &mut nodes {
        node.walk_mut(&mut |node| {
            for action in &mut node.actions {
                let Some(map) = action.section10s.first_mut().filter(|_| action.r#type == STATE_MAP_ACTION) else {
                    continue;
                };
                *map = vec![map.first().copied().unwrap_or(0); host_states.max(1)];
            }
        });
    }
    nodes
}

/// A new effect with a node, and the states and settings of the effect that has it now.
pub fn extract_effect(host: &Fxr, game: FxrGame, id: i32, node: &FxrNode) -> Fxr {
    let mut effect = Fxr::new(game, id);
    if !host.states.is_empty() {
        effect.states = host.states.iter().map(FxrState::as_new).collect();
    }
    effect.root.actions = host.root.actions.iter().map(FxrAction::as_new).collect();
    effect.root.children.push(node.as_new());
    effect
}

/// What would play differently if a node were in an effect of its own. Its time in a state would only start when the
/// Proxy node runs, which is at once below the root.
pub fn extract_differences(host: &Fxr, is_below_root: bool) -> Vec<&'static str> {
    if host.states.len() > 1 && !is_below_root {
        vec!["state-timing"]
    } else {
        Vec::new()
    }
}

// ---- Slots of configs ----

/// The slots that a config has in a game: which types each can hold. `None` if it has no fixed ones.
pub fn slots(schema: &FxrSchema, config_type: i32, game: FxrGame) -> Option<&[Vec<i32>]> {
    let slots = schema.config_slots.get(&config_type)?;
    let is_used = |types: &Vec<i32>| types.iter().any(|&t| schema.layout(t, game).is_some());
    let count = slots.iter().rposition(is_used).map_or(0, |last| last + 1);
    Some(&slots[..count])
}

/// The name of a slot, such as `NodeMovement`.
pub fn slot_name(schema: &FxrSchema, types: &[i32], index: usize) -> String {
    let named = types.iter().find_map(|&t| schema.action(t)?.slot.clone());
    named.unwrap_or_else(|| format!("Slot {index}"))
}

/// Whether the game takes an empty action in a slot.
pub fn can_be_empty(schema: &FxrSchema, types: &[i32], index: usize) -> bool {
    schema.slots.get(&slot_name(schema, types, index)).is_none_or(|slot| slot.nullable)
}

fn action_name(schema: &FxrSchema, action_type: i32) -> String {
    schema.action(action_type).map_or_else(|| action_type.to_string(), |action| action.name.clone())
}

/// What doesn't fit the slots of a node's configs. Fewer actions than slots are none: some of Sekiro's have fewer.
pub fn slot_problems(schema: &FxrSchema, game: FxrGame, node: &FxrNode, text: &Text) -> Vec<String> {
    let mut problems = Vec::new();
    for (number, FxrConfig { r#type, actions }) in node.configs.iter().enumerate() {
        let Some(slots) = slots(schema, (*r#type).into(), game) else { continue };
        let config = number.to_string();
        for (index, action) in actions.iter().enumerate() {
            let (action_type, place) = (i32::from(action.r#type), index.to_string());
            let name = action_name(schema, action_type);
            let Some(types) = slots.get(index) else {
                problems.push(text("FX_Check_Slot_Extra", &[&config, &name, &place]));
                continue;
            };
            if action_type == 0 {
                if !can_be_empty(schema, types, index) {
                    problems.push(text("FX_Check_Slot_Empty", &[&config, &place]));
                }
            } else if !types.contains(&action_type) {
                let own = schema.slot_of((*r#type).into(), action_type).map_or(-1, |slot| slot as i32);
                problems.push(text("FX_Check_Slot_Wrong", &[&config, &name, &place, &own.to_string()]));
            }
        }
    }
    problems
}

/// What is wrong with a node by itself: a proxy without an effect, no configs, or a state map that doesn't fit.
pub fn structure_problems(
    states: usize,
    effect_id: i32,
    exists: &dyn Fn(i32) -> bool,
    node: &FxrNode,
    text: &Text,
) -> Vec<String> {
    let mut problems = Vec::new();
    if node.r#type == PROXY {
        match target(node) {
            Some(id) if id == effect_id => problems.push(text("FX_Check_Proxy_Self", &[])),
            Some(id) if !exists(id) => problems.push(text("FX_Check_Proxy_Missing", &[&effect_name(id)])),
            Some(_) => {}
            None => problems.push(text("FX_Check_Proxy_No_Id", &[])),
        }
    } else if node.r#type != ROOT && node.configs.is_empty() {
        problems.push(text("FX_Check_No_Configs", &[]));
    }
    if let Some(map) = state_map(node).filter(|_| !node.configs.is_empty()) {
        let configs = node.configs.len();
        if map.iter().any(|&index| usize::try_from(index).map_or(true, |index| index >= configs)) {
            problems.push(text("FX_Check_Map_Range", &[&configs.to_string()]));
        }
        if map.len() != states {
            problems.push(text("FX_Check_Map_Count", &[&map.len().to_string(), &states.to_string()]));
        }
    }
    problems
}

// ---- Labels ----

/// What a node does, for the tree: the effect that it starts, or the appearance with its texture or model, and the
/// emitter, of the config that it uses in a state.
pub fn summary(schema: &FxrSchema, game: FxrGame, node: &FxrNode, state: i32) -> Option<String> {
    if node.r#type == PROXY {
        return target(node).map(effect_name);
    }
    let config = node.configs.get(config_index(state_map(node), node.configs.len(), state).unwrap_or(0))?;
    let (mut appearance, mut emitter) = (None, None);
    for action in &config.actions {
        let view = FxrActionView::new(schema, action, game);
        let Some(definition) = view.definition() else { continue };
        if definition.is_appearance && appearance.is_none() {
            appearance = Some(match resource(&view) {
                Some(resource) => format!("{} {resource}", definition.name),
                None => definition.name.clone(),
            });
        } else if emitter.is_none() && definition.slot.as_deref() == Some("Emitter") {
            emitter = Some(definition.name.clone());
        }
    }
    let parts: Vec<_> = appearance.into_iter().chain(emitter).collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// The first texture or model that an action has: `s12345`, `model s12345`.
fn resource(view: &FxrActionView<&FxrAction>) -> Option<String> {
    if !view.is_typed() {
        return None;
    }
    view.names().find_map(|name| {
        let kind = view.describe(name)?.resource.as_deref().filter(|_| view.is_stored(name))?;
        let prefix = match kind {
            "texture" => "",
            "model" => "model ",
            _ => return None,
        };
        let id = match view.kind_of(name) {
            FxrValueKind::Field => view.get_int(name).ok()?,
            FxrValueKind::Property => {
                let curve = FxrCurve::decode(view.get_property(name).ok()??).ok()?;
                // `Math.Round` of .NET
                f64::from(*curve.constant?.first()?).round_ties_even() as i32
            }
            _ => return None,
        };
        (id > 0).then(|| format!("{prefix}s{id:05}"))
    })
}
