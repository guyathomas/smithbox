use super::*;

/// Any object of an effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ObjectId {
    Node(NodeId),
    Container(ContainerId),
    State(StateId),
    Transition(TransitionId),
    Action(ActionId),
    ActionData(ActionDataId),
    Modifier(ModifierId),
    Record(RecordId),
}

/// What refers to other objects. The order is the one the file's reader follows them in.
pub(super) trait Links {
    fn links(&self, _visit: &mut dyn FnMut(ObjectId)) {}

    /// Replaces each reference, also the empty ones. A reference that can't be empty is kept when there is nothing (or
    /// the wrong kind of object) to replace it with.
    fn map_links(&mut self, _map: &mut dyn FnMut(Option<ObjectId>) -> Option<ObjectId>) {}
}

macro_rules! no_links {
    ($($type:ty),*) => { $(impl Links for $type {})* };
}

no_links!(i32, f32, i16, u8, [f32; 8], Vec<i32>, Vec<IntTick>, Vec<FloatTick>, Vec<Float3Tick>, Vec<ColorTick>);
no_links!(Vec<Color3Tick>, RangedFloat3Ticks, RangedColor3Ticks);

macro_rules! id_links {
    ($($type:ident => $kind:ident,)*) => {$(
        impl Links for Id<$type> {
            fn links(&self, visit: &mut dyn FnMut(ObjectId)) {
                visit(ObjectId::$kind(*self));
            }

            fn map_links(&mut self, map: &mut dyn FnMut(Option<ObjectId>) -> Option<ObjectId>) {
                if let Some(ObjectId::$kind(id)) = map(Some(ObjectId::$kind(*self))) {
                    *self = id;
                }
            }
        }

        impl Links for Option<Id<$type>> {
            fn links(&self, visit: &mut dyn FnMut(ObjectId)) {
                if let Some(id) = self {
                    visit(ObjectId::$kind(*id));
                }
            }

            fn map_links(&mut self, map: &mut dyn FnMut(Option<ObjectId>) -> Option<ObjectId>) {
                *self = match map(self.map(ObjectId::$kind)) {
                    Some(ObjectId::$kind(id)) => Some(id),
                    _ => None,
                };
            }
        }

        impl Links for Vec<Id<$type>> {
            fn links(&self, visit: &mut dyn FnMut(ObjectId)) {
                self.iter().for_each(|id| id.links(visit));
            }

            fn map_links(&mut self, map: &mut dyn FnMut(Option<ObjectId>) -> Option<ObjectId>) {
                self.iter_mut().for_each(|id| id.map_links(map));
            }
        }

        impl Links for Vec<Option<Id<$type>>> {
            fn links(&self, visit: &mut dyn FnMut(ObjectId)) {
                self.iter().for_each(|id| id.links(visit));
            }

            fn map_links(&mut self, map: &mut dyn FnMut(Option<ObjectId>) -> Option<ObjectId>) {
                self.iter_mut().for_each(|id| id.map_links(map));
            }
        }
    )*};
}

id_links! {
    Node => Node,
    Container => Container,
    State => State,
    Transition => Transition,
    Action => Action,
    ActionData => ActionData,
    Modifier => Modifier,
    Record => Record,
}

macro_rules! field_links {
    ($($type:ident { $($field:ident),* })*) => {$(
        impl Links for $type {
            fn links(&self, visit: &mut dyn FnMut(ObjectId)) {
                $(self.$field.links(visit);)*
            }

            fn map_links(&mut self, map: &mut dyn FnMut(Option<ObjectId>) -> Option<ObjectId>) {
                $(self.$field.map_links(map);)*
            }
        }
    )*};
}

field_links! {
    Container { nodes, action_data, modifier, record }
    State { transitions, actions }
    Transition { target_state, evaluator_node }
    Action { container }
    ActionData { parent_container }
}

impl Fxr1 {
    fn object(&self, id: ObjectId) -> Option<&dyn Links> {
        fn found<T: Links>(object: Option<&T>) -> Option<&dyn Links> {
            object.map(|o| o as &dyn Links)
        }
        match id {
            ObjectId::Node(id) => found(self.nodes.get(id)),
            ObjectId::Container(id) => found(self.containers.get(id)),
            ObjectId::State(id) => found(self.states.get(id)),
            ObjectId::Transition(id) => found(self.transitions.get(id)),
            ObjectId::Action(id) => found(self.actions.get(id)),
            ObjectId::ActionData(id) => found(self.action_data.get(id)),
            ObjectId::Modifier(_) | ObjectId::Record(_) => None,
        }
    }

    fn object_mut(&mut self, id: ObjectId) -> Option<&mut dyn Links> {
        fn found<T: Links>(object: Option<&mut T>) -> Option<&mut dyn Links> {
            object.map(|o| o as &mut dyn Links)
        }
        match id {
            ObjectId::Node(id) => found(self.nodes.get_mut(id)),
            ObjectId::Container(id) => found(self.containers.get_mut(id)),
            ObjectId::State(id) => found(self.states.get_mut(id)),
            ObjectId::Transition(id) => found(self.transitions.get_mut(id)),
            ObjectId::Action(id) => found(self.actions.get_mut(id)),
            ObjectId::ActionData(id) => found(self.action_data.get_mut(id)),
            ObjectId::Modifier(_) | ObjectId::Record(_) => None,
        }
    }

    /// The objects one refers to, in file order. An object can be there twice.
    pub fn links(&self, id: ObjectId) -> Vec<ObjectId> {
        let mut links = Vec::new();
        if let Some(object) = self.object(id) {
            object.links(&mut |link| links.push(link));
        }
        links
    }

    /// Replaces each reference of an object, the empty ones included. One that can't be empty is kept when the result is
    /// empty, or another kind of object.
    pub fn map_links(&mut self, id: ObjectId, mut map: impl FnMut(Option<ObjectId>) -> Option<ObjectId>) {
        if let Some(object) = self.object_mut(id) {
            object.map_links(&mut map);
        }
    }

    /// Every object that can be reached from another, itself first, each once, depth first.
    pub fn walk(&self, start: ObjectId) -> Vec<ObjectId> {
        let mut seen = HashSet::new();
        let mut order = Vec::new();
        let mut stack = vec![start];
        while let Some(id) = stack.pop() {
            if seen.insert(id) {
                order.push(id);
                stack.extend(self.links(id).into_iter().rev().filter(|link| !seen.contains(link)));
            }
        }
        order
    }
}
