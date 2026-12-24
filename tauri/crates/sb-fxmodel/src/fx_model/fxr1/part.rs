use sb_fx::fxr1::{Arena, Container, ContainerId, Fxr1, Node, ObjectId, State, StateId};
use std::collections::HashMap;
use std::fmt::Debug;

/// An action, a call or an exit with all that belongs to it, to be put in the same or another effect of its game.
///
/// An exit in it leads nowhere, which ends the effect.
#[derive(Debug, Clone)]
pub struct Fxr1Part {
    /// Only has what the part needs. The targets of exits are the states of the effect it came from.
    objects: Fxr1,
    object: ObjectId,
}

impl Fxr1Part {
    /// Copies an object and what it refers to, but not the states that exits lead to.
    pub(super) fn with_targets(file: &Fxr1, object: ObjectId) -> Option<Self> {
        let mut objects = Fxr1 { version: file.version, wide: file.wide, ..Fxr1::default() };
        let object = copy(file, object, &mut objects)?;
        Some(Self { objects, object })
    }

    pub(super) fn new(file: &Fxr1, object: ObjectId) -> Option<Self> {
        let mut part = Self::with_targets(file, object)?;
        part.objects.transitions.iter_mut().for_each(|(_, exit)| exit.target_state = None);
        Some(part)
    }

    pub(super) fn object(&self) -> ObjectId {
        self.object
    }

    /// Whether it goes into a state, and not into a list of calls or exits.
    pub fn is_action(&self) -> bool {
        matches!(self.object, ObjectId::Action(_))
    }

    /// Whether a file is of the same kind as the one it came from.
    pub(super) fn fits(&self, file: &Fxr1) -> bool {
        (self.objects.version, self.objects.wide) == (file.version, file.wide)
    }

    /// Puts a copy among the objects of a file, where nothing refers to it yet.
    pub(super) fn add_to(&self, file: &mut Fxr1) -> Option<ObjectId> {
        copy(&self.objects, self.object, file)
    }

    /// How many nodes of each container are packed in a v2 file, by the places of the containers in the part.
    pub(super) fn packed_counts(&self) -> Vec<i32> {
        self.containers().into_iter().filter_map(|id| Some(self.objects.containers.get(id)?.v2_packed_read)).collect()
    }

    pub(super) fn set_packed_counts(&mut self, counts: &[i32]) {
        for (id, &count) in self.containers().into_iter().zip(counts) {
            if let Some(container) = self.objects.containers.get_mut(id) {
                container.v2_packed_read = count;
            }
        }
    }

    fn containers(&self) -> Vec<ContainerId> {
        let objects = self.objects.walk(self.object).into_iter();
        let containers = objects.filter_map(|object| match object {
            ObjectId::Container(id) => Some(id),
            _ => None,
        });
        containers.collect()
    }

    /// All that is in it as a text, which another part with the same contents also has.
    pub(super) fn into_text(self) -> String {
        fn add<T: Debug>(texts: &mut Vec<String>, objects: &Arena<T>) {
            texts.extend(objects.iter().map(|(_, object)| format!("{object:?}")));
        }
        let mut objects = self.objects;
        // Only where they are in the file
        objects.containers.iter_mut().for_each(|(_, container)| container.v2_packed_read = -1);
        let mut texts = Vec::new();
        add(&mut texts, &objects.nodes);
        add(&mut texts, &objects.containers);
        add(&mut texts, &objects.states);
        add(&mut texts, &objects.transitions);
        add(&mut texts, &objects.actions);
        add(&mut texts, &objects.action_data);
        add(&mut texts, &objects.modifiers);
        add(&mut texts, &objects.records);
        texts.join(" ")
    }

    /// An effect with nothing but one state, which has the action or exit.
    pub(super) fn into_file(self) -> Fxr1 {
        let mut file = self.objects;
        let mut state = State::default();
        match self.object {
            ObjectId::Action(id) => state.actions.push(id),
            ObjectId::Transition(id) => state.transitions.push(id),
            _ => {}
        }
        let states = vec![file.states.push(state)];
        let [container1, container2] = [(); 2].map(|()| file.containers.push(Container::default()));
        file.root = Some(file.nodes.push(Node::EffectCreateNode133 {
            effect_id: 0,
            v2_unk10: 0,
            v2_unk18: 0,
            v2_unk20: 0,
            unk: 0,
            container1,
            container2: (file.version == 1).then_some(container2),
            states,
            v2_node: None,
        }));
        file
    }
}

/// Copies an object and what it refers to from one file to another. The targets of exits stay the states they are. None
/// if something isn't there.
fn copy(from: &Fxr1, start: ObjectId, to: &mut Fxr1) -> Option<ObjectId> {
    let mut copies = HashMap::new();
    let mut stack = vec![start];
    while let Some(id) = stack.pop() {
        if copies.contains_key(&id) {
            continue;
        }
        copies.insert(id, push(from, id, to)?);
        let target = target(from, id).map(ObjectId::State);
        // The container that action data was read with is one that refers to it already, or that isn't copied
        if !matches!(id, ObjectId::ActionData(_)) {
            stack.extend(from.links(id).into_iter().filter(|&link| Some(link) != target).rev());
        }
    }
    for (&old, &new) in &copies {
        let target = target(from, old);
        to.map_links(new, |link| copies.get(&link?).copied());
        if let ObjectId::Transition(new) = new {
            to.transitions.get_mut(new)?.target_state = target;
        }
    }
    copies.get(&start).copied()
}

fn target(file: &Fxr1, id: ObjectId) -> Option<StateId> {
    match id {
        ObjectId::Transition(id) => file.transitions.get(id)?.target_state,
        _ => None,
    }
}

/// Adds a copy of an object that still refers to the same ones.
fn push(from: &Fxr1, id: ObjectId, to: &mut Fxr1) -> Option<ObjectId> {
    Some(match id {
        ObjectId::Node(id) => ObjectId::Node(to.nodes.push(from.nodes.get(id)?.clone())),
        ObjectId::Container(id) => ObjectId::Container(to.containers.push(from.containers.get(id)?.clone())),
        ObjectId::State(id) => ObjectId::State(to.states.push(from.states.get(id)?.clone())),
        ObjectId::Transition(id) => ObjectId::Transition(to.transitions.push(from.transitions.get(id)?.clone())),
        ObjectId::Action(id) => ObjectId::Action(to.actions.push(from.actions.get(id)?.clone())),
        ObjectId::ActionData(id) => ObjectId::ActionData(to.action_data.push(from.action_data.get(id)?.clone())),
        ObjectId::Modifier(id) => ObjectId::Modifier(to.modifiers.push(from.modifiers.get(id)?.clone())),
        ObjectId::Record(id) => ObjectId::Record(to.records.push(from.records.get(id)?.clone())),
    })
}
