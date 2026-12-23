use std::collections::HashSet;

use sb_havok::Record;

use super::symbols::{is_state, text, Behavior};
use crate::doc_model::{class_of, for_each_child, Place};

/// How many objects between a node and one below it are looked through. The longest way in Elden Ring and Dark Souls 3 is from
/// a state over its `hkbStateMachine::TransitionInfoArray`, a transition and an `hkbManualSelectorTransitionEffect` to an
/// `hkbGeneratorTransitionEffect`.
const MAX_DEPTH: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A generator or a state.
    Node,
    /// Something between nodes, such as the child of a blender or a list of transitions.
    Between,
    /// Something that isn't looked into: transition effects, modifiers, bindings and the like.
    Aside,
}

fn kind(record: &Record) -> Kind {
    let ty = record.ty();
    match &*class_of(ty).name {
        // Such an effect plays generators of its own, which only it leads to
        "StateInfo" | "hkbStateMachineStateInfo" | "hkbGeneratorTransitionEffect" => Kind::Node,
        // Has a list of effects, which can be of that kind
        "hkbManualSelectorTransitionEffect" => Kind::Between,
        "hkbVariableBindingSet" | "hkPropertyBag" | "hkbBehaviorGraphData" | "hkbBehaviorGraphStringData" => {
            Kind::Aside
        }
        // Transition effects are generators too, but they belong to a transition
        _ if ["hkbTransitionEffect", "hkbModifier", "hkbCondition"].iter().any(|class| ty.is_a(class)) => Kind::Aside,
        _ if ty.is_a("hkbGenerator") => Kind::Node,
        _ => Kind::Between,
    }
}

/// Whether the outline shows an object: a state, or a generator that isn't a transition effect.
pub fn is_outline_node(record: &Record) -> bool {
    kind(record) == Kind::Node
}

impl<'a> Behavior<'a> {
    pub fn is_outline_node(&self, object: &Place) -> bool {
        self.record(object).is_some_and(is_outline_node)
    }

    /// The nodes right below a node.
    pub fn outline_children(&self, node: &Place) -> Vec<Place> {
        let mut found = Vec::new();
        if let Some(record) = self.record(node) {
            self.collect(node, record, 0, &mut HashSet::from([node.clone()]), &mut found);
        }
        found
    }

    fn collect(&self, place: &Place, record: &Record, depth: usize, seen: &mut HashSet<Place>, found: &mut Vec<Place>) {
        let mut children = Vec::new();
        for_each_child(self.document, place, record, |place, record| children.push((place, record)));
        for (place, record) in children {
            if !seen.insert(place.clone()) {
                continue;
            }
            match kind(record) {
                Kind::Node => found.push(place),
                Kind::Between if depth < MAX_DEPTH => self.collect(&place, record, depth + 1, seen, found),
                _ => {}
            }
        }
    }

    /// The objects above one, each the first of its parents that isn't a transition effect, a binding or the like. So a generator
    /// that a transition effect has is found below its real parent. Ends when it comes to one again.
    pub(super) fn above(&self, object: &Place) -> impl Iterator<Item = &'a Place> + 'a {
        let behavior = *self;
        let parent = move |object: &Place| {
            let mut parents = behavior.symbols.parents(object);
            let first = parents.clone().next();
            parents.find(|parent| behavior.record(parent).is_some_and(|record| kind(record) != Kind::Aside)).or(first)
        };
        let mut seen = HashSet::new();
        let first = parent(object);
        std::iter::successors(first, move |object| parent(object)).take_while(move |object| seen.insert(*object))
    }

    /// The object when the outline shows it, or the nearest node above it.
    pub fn outline_node(&self, object: &Place) -> Option<Place> {
        if self.is_outline_node(object) {
            return Some(object.clone());
        }
        self.above(object).find(|place| self.is_outline_node(place)).cloned()
    }

    /// The nodes above a node, which have to be open to show it.
    pub fn outline_path(&self, node: &Place) -> Vec<Place> {
        self.above(node).filter(|place| self.is_outline_node(place)).cloned().collect()
    }

    /// A short word for what a node is.
    pub fn outline_tag(&self, node: &Place) -> &'static str {
        match self.class_name(node) {
            "hkbBehaviorGraph" => "Graph",
            "hkbStateMachine" => "SM",
            "StateInfo" | "hkbStateMachineStateInfo" => "State",
            "CustomManualSelectorGenerator" => "CMSG",
            "hkbManualSelectorGenerator" => "Selector",
            "hkbClipGenerator" => "Clip",
            "hkbBlenderGenerator" => "Blend",
            "hkbLayerGenerator" => "Layer",
            "hkbScriptGenerator" => "Script",
            "hkbModifierGenerator" => "Modifier",
            "hkbBehaviorReferenceGenerator" => "Behavior Ref",
            "hkbReferencePoseGenerator" => "Ref Pose",
            "hkbGeneratorTransitionEffect" => "Generator Effect",
            class => class,
        }
    }

    /// The name of a node with what a modder looks for: the id of a state, the animation of a selector or clip.
    pub fn outline_label(&self, node: &Place) -> String {
        let Some(record) = self.record(node) else { return String::new() };
        let class = &*class_of(record.ty()).name;
        let name = Some(text(record, "name")).filter(|name| !name.is_empty()).unwrap_or(class);
        let detail = match class {
            _ if is_state(record) => format!("id {}", self.int(node, "stateId")),
            "CustomManualSelectorGenerator" => format!("anim {}", self.int(node, "animId")),
            "hkbClipGenerator" => {
                Some(text(record, "animationName")).filter(|animation| *animation != name).unwrap_or("").into()
            }
            "hkbBehaviorReferenceGenerator" => text(record, "behaviorName").to_owned(),
            _ => String::new(),
        };
        if detail.is_empty() {
            name.to_owned()
        } else {
            format!("{name}  [{detail}]")
        }
    }
}
