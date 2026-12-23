//! Small effects made by hand.

use crate::open_own;
use sb_fx::ffxdlse::FfxGame;
use sb_fx::fxr1::{
    Action, ActionId, Container, ContainerId, Fxr1, Node, NodeId, State, StateId, Transition, TransitionId,
};
use sb_fxmodel::fx_model::{FxEffect, Fxr1Effect, ItemId};

/// The type of the actions made here, which the schema doesn't have.
pub const TYPE: i32 = 424242;

/// An effect with nothing but one state.
pub fn alone(game: FfxGame) -> Fxr1 {
    let version = if game == FfxGame::BB { 2 } else { 1 };
    let mut file = Fxr1 { version, wide: game != FfxGame::DS1, ..Fxr1::default() };
    file.root = Some(root(&mut file, 1));
    file
}

/// A root with some empty states.
pub fn root(file: &mut Fxr1, state_count: usize) -> NodeId {
    let containers = [(); 2].map(|()| container(file, &[]));
    let states = (0..state_count).map(|_| file.states.push(State::default())).collect();
    file.nodes.push(Node::EffectCreateNode133 {
        effect_id: 5,
        v2_unk10: 0,
        v2_unk18: 0,
        v2_unk20: 0,
        unk: 0,
        container1: containers[0],
        container2: (file.version == 1).then_some(containers[1]),
        states,
        v2_node: None,
    })
}

/// Two roots with two states each.
pub fn two_roots(game: FfxGame) -> (Fxr1, [NodeId; 2]) {
    let mut file = alone(game);
    let roots = [(); 2].map(|()| root(&mut file, 2));
    let nodes = roots.iter().copied().map(Some).collect();
    file.root = Some(file.nodes.push(Node::EffectCreateNode134 { effect_id: 5, unk: 0, nodes }));
    (file, roots)
}

pub fn container(file: &mut Fxr1, nodes: &[NodeId]) -> ContainerId {
    file.containers.push(Container { nodes: nodes.iter().copied().map(Some).collect(), ..Container::default() })
}

pub fn states(file: &Fxr1, root: NodeId) -> Vec<StateId> {
    let Some(Node::EffectCreateNode133 { states, .. }) = file.nodes.get(root) else { panic!() };
    states.clone()
}

pub fn first_state(file: &Fxr1) -> StateId {
    states(file, file.root.unwrap())[0]
}

pub fn add_action(file: &mut Fxr1, state: StateId, container: ContainerId) -> ActionId {
    let action = file.actions.push(Action { action_type: TYPE, container });
    file.states.get_mut(state).unwrap().actions.push(action);
    action
}

pub fn add_exit(file: &mut Fxr1, state: StateId, target: Option<StateId>, condition: Option<NodeId>) -> TransitionId {
    let exit = file.transitions.push(Transition { target_state: target, evaluator_node: condition });
    file.states.get_mut(state).unwrap().transitions.push(exit);
    exit
}

/// An effect with one action that has these values, and the action.
pub fn with_values(game: FfxGame, values: &[Node]) -> (FxEffect, ItemId) {
    let mut file = alone(game);
    let nodes: Vec<NodeId> = values.iter().map(|node| file.nodes.push(node.clone())).collect();
    let (state, container) = (first_state(&file), container(&mut file, &nodes));
    add_action(&mut file, state, container);
    let effect = FxEffect::from(open_own(file));
    let action = effect.states()[0].actions[0];
    (effect, action)
}

/// An effect with one exit, whose condition is made by a function, and the exit.
pub fn with_exit(make: impl FnOnce(&mut Fxr1) -> Option<NodeId>) -> (FxEffect, ItemId) {
    let mut file = alone(FfxGame::DS1);
    let (state, condition) = (first_state(&file), make(&mut file));
    add_exit(&mut file, state, None, condition);
    let effect = FxEffect::from(open_own(file));
    let exit = effect.states()[0].transitions[0].id;
    (effect, exit)
}

/// A value that is wrapped in a number.
pub fn wrapped(file: &mut Fxr1, node: Node, value: f32) -> NodeId {
    let node = Some(file.nodes.push(node));
    file.nodes.push(Node::FloatWrapNode82 { node, value })
}

pub fn call(effect_id: i32, container: Option<ContainerId>) -> Node {
    Node::EffectCallNode { effect_id, container, unk: 0 }
}

pub fn fxr1(effect: &FxEffect) -> &Fxr1Effect {
    let FxEffect::Fxr1(effect) = effect else { panic!() };
    effect
}

pub fn fxr1_mut(effect: &mut FxEffect) -> &mut Fxr1Effect {
    let FxEffect::Fxr1(effect) = effect else { panic!() };
    effect
}
