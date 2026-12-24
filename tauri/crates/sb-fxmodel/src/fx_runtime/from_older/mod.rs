//! Definitions from an effect of an older format: DLSE (DES, DS2, DS2S) and FXR1 (DS1, DS1R, BB).
//!
//! What an action does is known from the names that the schema gives its values. Each state becomes a config of the
//! nodes it lists. An effect that is called is a node, and what it is depends on what it is called with:
//!
//! - an emitter: particles from a periodic emitter
//! - an appearance without an emitter: one particle for as long as the node lasts
//! - an interval and children, but neither of these: an emitter of nodes
//! - one of the templates for levels of detail: these
//! - nothing: the effect itself is played
//!
//! Choices that aren't certain are marked with "(provisional)". What has no counterpart is counted in
//! [`FxEffectDef::unmapped`].

mod action;
mod appearance;
mod config;
mod gpu;

use super::{
    FxComparison, FxCondition, FxConfigDef, FxEffectDef, FxEmitterKind, FxNodeDef, FxNodeKind, FxProxyTarget,
    FxStateExit, FxStateExits, FxStateLogic, FxValue,
};
use crate::fx_model::{
    FxContent, FxEffect, FxExpression, FxExpressionKind, FxNodeKind as ModelNodeKind, FxState, FxValue as Shown, ItemId,
};
use action::{first_number, seconds, value, Action};
use indexmap::IndexMap;
use sb_fx::ffxdlse::{FfxGame, FfxSchema};
use std::sync::Arc;

/// The templates for levels of detail, with five children and four distances.
const LOD_TEMPLATES: std::ops::RangeInclusive<i32> = 2116..=2119;

/// The actions that only list effects.
const CHILD_LISTS: [i32; 5] = [14, 17, 79, 87, 95];

/// More are only in a damaged file.
const MAX_NODES: usize = 4000;
const MAX_LISTS: usize = 40_000;
/// How many calls can be in each other. In a damaged FXR1, one can be in itself.
const MAX_DEPTH: usize = 64;

impl FxEffectDef {
    /// The definition of an effect of any game. Its ids are those of the model.
    pub fn from_effect(effect: &FxEffect) -> Self {
        let (schema, game) = match effect {
            FxEffect::Fxr(effect) => {
                return Self::from_fxr(effect.schema(), effect.game(), effect.fxr(), effect.node_ids());
            }
            FxEffect::Dlse(effect) => (effect.schema(), effect.game()),
            FxEffect::Fxr1(effect) => (effect.schema(), effect.game()),
        };
        Builder { effect, schema, game, unmapped: IndexMap::new(), nodes: 0, lists: 0 }.effect()
    }
}

struct Builder<'a> {
    effect: &'a FxEffect,
    schema: &'a FfxSchema,
    game: FfxGame,
    unmapped: IndexMap<String, usize>,
    nodes: usize,
    lists: usize,
}

impl Builder<'_> {
    fn note(&mut self, reason: impl Into<String>) {
        *self.unmapped.entry(reason.into()).or_default() += 1;
    }

    fn effect(mut self) -> FxEffectDef {
        let id = self.effect.effect_id();
        let root = self.effect.root().and_then(|root| self.effect.node(root));
        let roots: Vec<_> = match &root {
            Some(root) if root.kind == ModelNodeKind::Roots => {
                let children = root.children.iter().filter_map(|&child| self.effect.node(child));
                children.filter_map(|child| Some((child.id, child.states?))).collect()
            }
            _ => Vec::new(),
        };
        let source = root.map(|root| root.id);
        if roots.len() < 2 {
            let mut def = self.part(id, &self.effect.states(), source);
            def.unmapped = self.unmapped;
            return def;
        }

        // Each root has states of its own, so each plays as an effect of its own. The whole ends when all have.
        let proxy = |(source, states): (ItemId, Vec<FxState>)| {
            let part = self.part(id, &states, Some(source));
            Arc::new(FxNodeDef {
                source: Some(source),
                kind: FxNodeKind::Proxy,
                proxy: Some(FxProxyTarget::Inline(Arc::new(part))),
                ..FxNodeDef::default()
            })
        };
        let children = roots.into_iter().map(proxy).collect();
        let root = FxNodeDef { source, kind: FxNodeKind::Root, children, ..FxNodeDef::default() };
        FxEffectDef {
            id,
            states: FxStateLogic::UntilChildrenEnd,
            root: Arc::new(root),
            untyped_actions: 0,
            unmapped: self.unmapped,
        }
    }

    /// The states of a root with the nodes that they list. What isn't shown is only counted for the whole effect.
    fn part(&mut self, id: i32, states: &[FxState], source: Option<ItemId>) -> FxEffectDef {
        let mut children = Vec::new();
        for (i, state) in states.iter().enumerate() {
            // A node is only there in the state that lists it
            let state_map: Vec<_> = (0..states.len()).map(|state| if state == i { 0 } else { -1 }).collect();
            for &action in &state.actions {
                let mut nodes = Vec::new();
                self.children_of(action, 0, &mut nodes);
                let nodes = nodes.into_iter().map(|node| FxNodeDef { state_map: Some(state_map.clone()), ..node });
                children.extend(nodes.map(Arc::new));
            }
        }
        FxEffectDef {
            id,
            states: FxStateLogic::Exits(states.iter().map(|state| self.exits(state)).collect()),
            root: Arc::new(FxNodeDef { source, kind: FxNodeKind::Root, children, ..FxNodeDef::default() }),
            untyped_actions: 0,
            unmapped: IndexMap::new(),
        }
    }

    /// A state without exits whose actions are all a5 ends the effect.
    fn exits(&self, state: &FxState) -> FxStateExits {
        let is_end = |&action: &ItemId| self.effect.action(action).is_some_and(|action| action.type_id == 5);
        let exits = state.transitions.iter();
        FxStateExits {
            ends: state.transitions.is_empty() && !state.actions.is_empty() && state.actions.iter().all(is_end),
            exits: exits
                .map(|exit| FxStateExit { target_state: exit.target_state, condition: condition(&exit.condition) })
                .collect(),
        }
    }

    // ---- Nodes ----

    /// Adds the nodes that an action has: the effects it calls, and those in the lists it calls.
    fn children_of(&mut self, action: ItemId, depth: usize, nodes: &mut Vec<FxNodeDef>) {
        for call in self.effect.action(action).map_or(Vec::new(), |action| action.calls) {
            self.add_call(call, depth, nodes);
        }
    }

    /// Adds the nodes of a call, if it is an effect or a list of them.
    fn add_call(&mut self, call: ItemId, depth: usize, nodes: &mut Vec<FxNodeDef>) {
        let Some(action) = self.effect.action(call) else { return };
        let is_list = action.target_effect.is_none() && CHILD_LISTS.contains(&action.type_id);
        if !is_list && action.target_effect.is_none() {
            return;
        }
        if depth == MAX_DEPTH || self.lists > MAX_LISTS {
            self.note("node limit");
        } else if let Some(target) = action.target_effect {
            nodes.extend(self.node(call, target, depth));
        } else {
            self.lists += 1;
            self.children_of(call, depth + 1, nodes);
        }
    }

    /// The node for an effect that is called. None if it is nothing.
    fn node(&mut self, call: ItemId, target: i32, depth: usize) -> Option<FxNodeDef> {
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            self.note("node limit");
            return None;
        }
        let values = self.effect.values(call)?;
        let mut node = FxNodeDef { source: Some(call), ..FxNodeDef::default() };
        if values.is_empty() {
            // Without values it isn't a template
            node.kind = FxNodeKind::Proxy;
            node.proxy = Some(FxProxyTarget::Effect(target));
            return (target > 0).then_some(node);
        }

        let layout = self.schema.node_layout(target, self.game).map(|layout| layout.for_count(values.len()));
        if layout.is_none() {
            self.note(format!("node type {target} without a layout"));
        }
        let names = layout.iter().flat_map(|slots| slots.iter()).map(|slot| slot.name.as_deref()).collect();
        let slots = Slots { names, values: &values };

        let mut children = Vec::new();
        for call in slots.values.iter().filter_map(call_of) {
            self.add_call(call, depth + 1, &mut children);
        }
        node.children = children.into_iter().map(Arc::new).collect();
        self.set_config(&mut node, target, &slots);
        Some(node)
    }

    /// What a node does by the values that its template is called with.
    fn set_config(&mut self, node: &mut FxNodeDef, template: i32, slots: &Slots) {
        let mut config = FxConfigDef {
            duration: slots.get("duration").and_then(seconds).or_else(|| Some(FxValue::constant(&[-1.0]))),
            delay: slots.get("delay").and_then(first_number).map_or(0.0, |delay| delay as f32),
            emission_time: slots.get("emissionTime").and_then(seconds),
            interval: slots.get("emissionInterval").and_then(seconds),
            total_emissions: slots.active("emissionCount"),
            per_emission: slots.active("perEmission").or_else(|| Some(FxValue::constant(&[1.0]))),
            ..FxConfigDef::default()
        };
        for call in slots.values.iter().filter_map(call_of) {
            if let Some(action) = Action::read(self.effect, self.schema, self.game, call) {
                config.read_node_action(&action);
            }
        }

        let emitter = self.action_in(slots, "emitter");
        let appearance = self.action_in(slots, "appearance");
        let movement = self.action_in(slots, "movement");
        node.kind = FxNodeKind::Basic;
        if LOD_TEMPLATES.contains(&template) {
            node.kind = FxNodeKind::LevelsOfDetail;
            // (provisional) The four growing ints after the five children are the distances
            let threshold = |i: usize| slots.values.get(5 + i).filter(|_| i < 4).and_then(first_number);
            config.lod_thresholds = Some([0, 1, 2, 3, 4].map(|i| threshold(i).map_or(10000, |value| value as i32)));
        } else if let Some(emitter) = emitter {
            config.emitter = FxEmitterKind::Periodic;
            self.read_emitter(&mut config, &emitter);
            if let Some(movement) = movement {
                self.read_movement(&mut config, &movement);
            }
            match appearance {
                Some(appearance) => self.read_appearance(&mut config, &appearance),
                None => self.note("particle node without an appearance"),
            }
        } else if let Some(appearance) = appearance {
            config.emitter = FxEmitterKind::OneTime;
            if let Some(movement) = movement {
                self.read_movement(&mut config, &movement);
            }
            self.read_appearance(&mut config, &appearance);
            if config.particle_duration.is_none() {
                config.particle_duration.clone_from(&config.duration);
            }
        } else if config.interval.is_some() && !node.children.is_empty() {
            node.kind = FxNodeKind::NodeEmitter;
            config.emitter = FxEmitterKind::Periodic;
        }
        node.configs.push(config);
    }

    /// The action in a slot. An a0 there means that it is empty.
    fn action_in(&self, slots: &Slots, name: &str) -> Option<Action> {
        let action = Action::read_all(self.effect, self.schema, self.game, call_of(slots.get(name)?)?)?;
        (action.type_id != 0).then_some(action)
    }
}

/// What a template is called with.
struct Slots<'a> {
    names: Vec<Option<&'a str>>,
    values: &'a [Shown],
}

impl Slots<'_> {
    fn get(&self, name: &str) -> Option<&Shown> {
        let is_name = |slot: &Option<&str>| slot.is_some_and(|slot| slot.eq_ignore_ascii_case(name));
        self.values.get(self.names.iter().position(is_name)?)
    }

    /// The value along the node's active time.
    fn active(&self, name: &str) -> Option<FxValue> {
        value(self.get(name)?, super::FxArgument::ActiveTime)
    }
}

fn call_of(value: &Shown) -> Option<ItemId> {
    match value.content {
        FxContent::Call(call) => Some(call),
        _ => None,
    }
}

/// A time in a condition is in seconds, as the model shows it. An effect that a preview plays has no arguments, but it
/// counts as having a parent, as one that a character starts has.
fn condition(expression: &FxExpression) -> FxCondition {
    let both = || match &expression.operands[..] {
        [left, right] => Some(Box::new([condition(left), condition(right)])),
        _ => None,
    };
    let found = match expression.kind {
        FxExpressionKind::Constant => expression.value.map(FxCondition::Constant),
        FxExpressionKind::StateTime | FxExpressionKind::CurrentTick => Some(FxCondition::StateTime),
        FxExpressionKind::TotalTick => Some(FxCondition::EffectTime),
        FxExpressionKind::External => Some(FxCondition::External(expression.index)),
        FxExpressionKind::ParentExists => Some(FxCondition::Constant(1.0)),
        FxExpressionKind::ChildExists => Some(FxCondition::ChildExists),
        FxExpressionKind::EmittersStopped => Some(FxCondition::EmittersStopped),
        FxExpressionKind::DistanceFromCamera => Some(FxCondition::DistanceFromCamera),
        FxExpressionKind::Not => {
            expression.operands.first().map(|operand| FxCondition::Not(Box::new(condition(operand))))
        }
        FxExpressionKind::And => both().map(FxCondition::And),
        FxExpressionKind::Or => both().map(FxCondition::Or),
        FxExpressionKind::Compare => {
            let comparison = expression.operator.and_then(FxComparison::from_symbol);
            comparison.zip(both()).map(|(comparison, operands)| FxCondition::Compare(comparison, operands))
        }
        FxExpressionKind::ArgumentA | FxExpressionKind::ArgumentB | FxExpressionKind::Unknown => None,
    };
    found.unwrap_or(FxCondition::Constant(0.0))
}
