//! Puts an effect in the order the games' tool wrote it in. Objects are grouped by kind into sections, and in each they
//! are in the order they are first reached in from the root, depth first. An object's transitions are only followed once
//! all the rest has been.
//!
//! Each object or list (a unit) is written by itself first, noting the offsets in it. Then the units are laid out and
//! the offsets filled in.

use super::action_data::field_data_order;
use super::*;
use std::collections::{HashMap, VecDeque};
use std::mem::take;

/// Types of actions whose nodes are packed: put at the end of a v2 file. As found in BB's effects.
const PACKED_ACTION_TYPES: [i32; 31] = [
    20, 27, 28, 29, 30, 31, 32, 40, 43, 45, 55, 59, 60, 61, 64, 65, 66, 70, 71, 84, 105, 107, 108, 117, 10000, 10003,
    10008, 10200, 10300, 10301, 10600,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Root,
    Container,
    State,
    Transition,
    Action,
    Data,
    Node,
    NodePointer,
    Late,
    ActionData,
    /// Nodes the conditions of transitions start with. Only if values are wide.
    Evaluator,
    /// The list of the nodes in a v2 root's container node.
    V2RootList,
    /// The lists of packed nodes.
    PackedData,
    PackedNode,
    /// The container nodes of v2 roots.
    V2Root141,
    /// Packed colours.
    PackedColor,
    /// Lists of packed colours.
    PackedLate,
}

impl Section {
    fn rank(self, version: i32, wide: bool) -> usize {
        use Section::*;
        let order: &[Section] = match (version, wide) {
            (2, _) => &[
                Root,
                Container,
                State,
                Transition,
                Action,
                Data,
                Evaluator,
                NodePointer,
                Node,
                Late,
                V2RootList,
                PackedData,
                PackedNode,
                V2Root141,
                PackedLate,
                PackedColor,
            ],
            (_, true) => {
                &[Root, Container, State, Transition, Action, Data, Evaluator, NodePointer, Node, Late, ActionData]
            }
            (_, false) => &[Root, Container, State, Transition, Action, Data, Node, NodePointer, Late, ActionData],
        };
        order.iter().position(|&section| section == self).unwrap_or(order.len())
    }

    fn align(self) -> i64 {
        match self {
            Self::Late | Self::ActionData | Self::PackedLate | Self::V2RootList => 16,
            _ => 4,
        }
    }
}

/// What an offset can lead to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Target {
    Object(ObjectId),
    /// States can be written twice, but their lists only are once.
    Transitions(StateId),
    Actions(StateId),
    /// An index in [`Shared::lists`].
    List(usize),
}

/// A list that is written after the object that has it.
#[derive(Debug)]
enum List<'a> {
    Ints(Vec<i32>),
    Floats(Vec<f32>),
    /// Four at a time, and so aligned.
    Vectors(Vec<f32>),
    States(&'a [StateId]),
    Nodes(&'a [Option<NodeId>]),
    /// The list of a container.
    Pointers(ContainerId, &'a [Option<NodeId>]),
}

/// What is known across units while they are written.
#[derive(Default)]
struct Shared<'a> {
    lists: Vec<List<'a>>,
    /// The container that was last written with each action data.
    parents: HashMap<ActionDataId, ContainerId>,
    /// The list that was last made for each container's nodes.
    pointers: HashMap<ContainerId, Target>,
    /// How many more items of lists may be written. A container is written anew for each action list it is in, so a
    /// damaged file whose lists overlap could go on for ever.
    items_left: usize,
}

/// Writes one object or list, and notes where the offsets in it are.
pub(super) struct Unit<'a> {
    fxr: &'a Fxr1,
    shared: Shared<'a>,
    bw: Writer,
    /// Offsets of other things.
    fixups: Vec<(i64, Target)>,
    /// Offsets of something in this unit.
    relative: Vec<(i64, i64)>,
    /// Upper halves of 64-bit values.
    garbage: Vec<i64>,
    /// States and containers in this unit.
    members: Vec<(i64, Target)>,
    /// Fields whose value isn't written yet, with where its offset goes.
    fields: Vec<(i64, &'a Field)>,
}

impl<'a> Unit<'a> {
    fn new(fxr: &'a Fxr1, shared: Shared<'a>) -> Self {
        let mut bw = Writer::new(fxr.big_endian);
        bw.varint_long = fxr.wide;
        Self {
            fxr,
            shared,
            bw,
            fixups: Vec::new(),
            relative: Vec::new(),
            garbage: Vec::new(),
            members: Vec::new(),
            fields: Vec::new(),
        }
    }

    fn is_v2(&self) -> bool {
        self.fxr.version == 2
    }

    /// The upper half of a 64-bit value, for now 0.
    pub(super) fn garbage(&mut self) -> Result<()> {
        if self.fxr.wide {
            self.garbage.push(self.bw.position());
            self.bw.write_u32(0);
        }
        Ok(())
    }

    // ---- Constants ----

    pub(super) fn zero(&mut self) -> Result<()> {
        self.int(&0)
    }

    pub(super) fn short_zero(&mut self) -> Result<()> {
        self.short(&0)
    }

    pub(super) fn wide_zero(&mut self) -> Result<()> {
        self.wide_int(&0)
    }

    pub(super) fn varint_zero(&mut self) -> Result<()> {
        self.varint(&0)
    }

    pub(super) fn varint_one(&mut self) -> Result<()> {
        self.varint(&1)
    }

    pub(super) fn v1_zeros(&mut self) -> Result<()> {
        for _ in 0..7 {
            self.v1_varint(&0)?;
        }
        Ok(())
    }

    // ---- Numbers ----

    pub(super) fn byte(&mut self, value: &u8) -> Result<()> {
        self.bw.write_u8(*value);
        Ok(())
    }

    pub(super) fn short(&mut self, value: &i16) -> Result<()> {
        self.bw.write_i16(*value);
        Ok(())
    }

    pub(super) fn int(&mut self, value: &i32) -> Result<()> {
        self.bw.write_i32(*value);
        Ok(())
    }

    pub(super) fn wide_int(&mut self, value: &i32) -> Result<()> {
        if self.fxr.wide {
            self.int(value)?;
        }
        Ok(())
    }

    pub(super) fn varint(&mut self, value: &i32) -> Result<()> {
        self.int(value)?;
        self.garbage()
    }

    pub(super) fn wide_varint(&mut self, value: &i32) -> Result<()> {
        if self.fxr.wide {
            self.varint(value)?;
        }
        Ok(())
    }

    pub(super) fn v1_varint(&mut self, value: &i32) -> Result<()> {
        if !self.is_v2() {
            self.varint(value)?;
        }
        Ok(())
    }

    pub(super) fn v2_varint(&mut self, value: &i32) -> Result<()> {
        if self.is_v2() {
            self.varint(value)?;
        }
        Ok(())
    }

    pub(super) fn single(&mut self, value: &f32) -> Result<()> {
        self.bw.write_f32(*value);
        Ok(())
    }

    pub(super) fn varint_single(&mut self, value: &f32) -> Result<()> {
        self.single(value)?;
        self.garbage()
    }

    pub(super) fn singles(&mut self, values: &[f32; 8]) -> Result<()> {
        self.bw.write_f32s(values);
        Ok(())
    }

    pub(super) fn ints(&mut self, values: &[i32]) -> Result<()> {
        self.list(List::Ints(values.to_vec()), values.len())?;
        self.count(values.len())
    }

    // ---- Keys ----

    fn keys(&mut self, times: Vec<f32>, values: List<'a>) -> Result<()> {
        let count = times.len();
        self.list(List::Floats(times), count)?;
        self.list(values, count)?;
        self.count(count)
    }

    pub(super) fn int_ticks(&mut self, ticks: &[IntTick]) -> Result<()> {
        let values = ticks.iter().map(|t| t.value).collect();
        self.keys(ticks.iter().map(|t| t.time).collect(), List::Ints(values))
    }

    pub(super) fn float_ticks(&mut self, ticks: &[FloatTick]) -> Result<()> {
        let values = ticks.iter().map(|t| t.value).collect();
        self.keys(ticks.iter().map(|t| t.time).collect(), List::Floats(values))
    }

    pub(super) fn float3_ticks(&mut self, ticks: &[Float3Tick]) -> Result<()> {
        self.keys(ticks.iter().map(|t| t.time).collect(), List::Floats(float3_values(ticks).collect()))
    }

    pub(super) fn color_ticks(&mut self, ticks: &[ColorTick]) -> Result<()> {
        let values = ticks.iter().flat_map(ColorTick::values).collect();
        self.keys(ticks.iter().map(|t| t.time).collect(), List::Vectors(values))
    }

    pub(super) fn color3_ticks(&mut self, ticks: &[Color3Tick]) -> Result<()> {
        let values = ticks.iter().flat_map(Color3Tick::values).collect();
        self.keys(ticks.iter().map(|t| t.time).collect(), List::Vectors(values))
    }

    /// The range is there even without keys.
    fn ranged_keys(&mut self, times: Vec<f32>, values: List<'a>) -> Result<()> {
        let count = times.len();
        self.list(List::Floats(times), count)?;
        self.list(values, 1)?;
        self.count(count)
    }

    pub(super) fn ranged_float3_ticks(&mut self, keys: &RangedFloat3Ticks) -> Result<()> {
        let values = keys.ticks.iter().flat_map(|t| [t.x, t.y, t.z]).chain([keys.min, keys.max]).collect();
        self.ranged_keys(keys.ticks.iter().map(|t| t.time).collect(), List::Floats(values))
    }

    pub(super) fn ranged_color3_ticks(&mut self, keys: &RangedColor3Ticks) -> Result<()> {
        let values = keys.ticks.iter().flat_map(Color3Tick::values).chain(keys.range).collect();
        self.ranged_keys(keys.ticks.iter().map(|t| t.time).collect(), List::Vectors(values))
    }

    pub(super) fn direct_float_ticks(&mut self, ticks: &[FloatTick]) -> Result<()> {
        self.bw.write_i32(length(ticks.len())?);
        ticks.iter().for_each(|t| self.bw.write_f32(t.time));
        ticks.iter().for_each(|t| self.bw.write_f32(t.value));
        Ok(())
    }

    pub(super) fn direct_float3_ticks(&mut self, ticks: &[Float3Tick]) -> Result<()> {
        self.bw.write_i32(length(ticks.len())?);
        ticks.iter().for_each(|t| self.bw.write_f32(t.time));
        float3_values(ticks).for_each(|value| self.bw.write_f32(value));
        Ok(())
    }

    // ---- Values of actions ----

    pub(super) fn field(&mut self, field: &'a Field) -> Result<()> {
        self.varint(&field.type_id())?;
        if !matches!(field, Field::Empty {}) {
            self.fields.push((self.bw.position(), field));
        }
        self.varint(&0)
    }

    pub(super) fn extra_nodes(&mut self, nodes: &'a Option<Ds1rExtraNodes>) -> Result<()> {
        match nodes {
            Some(nodes) if self.fxr.wide => nodes.write(self),
            None if self.fxr.wide => {
                Err(Error::invalid_operation("Action data has no DS1R values, but the file is wide"))
            }
            _ => Ok(()),
        }
    }

    // ---- References ----

    fn pointer(&mut self, target: Option<Target>) -> Result<()> {
        if let Some(target) = target {
            self.fixups.push((self.bw.position(), target));
        }
        self.varint(&0)
    }

    /// The offset of a list. An empty one has none.
    fn list(&mut self, list: List<'a>, count: usize) -> Result<()> {
        if count == 0 {
            return self.pointer(None);
        }
        self.shared.lists.push(list);
        self.pointer(Some(Target::List(self.shared.lists.len() - 1)))
    }

    fn charge(&mut self, items: usize) -> Result<()> {
        let left = self.shared.items_left.checked_sub(items);
        self.shared.items_left =
            left.ok_or_else(|| Error::invalid_operation("The effect's objects overlap too much"))?;
        Ok(())
    }

    fn count(&mut self, count: usize) -> Result<()> {
        self.varint(&length(count)?)
    }

    pub(super) fn node(&mut self, node: &Option<NodeId>) -> Result<()> {
        self.pointer(node.map(|id| Target::Object(ObjectId::Node(id))))
    }

    pub(super) fn v2_node(&mut self, node: &Option<NodeId>) -> Result<()> {
        if self.is_v2() {
            self.node(node)?;
        }
        Ok(())
    }

    pub(super) fn nodes(&mut self, nodes: &'a [Option<NodeId>]) -> Result<()> {
        self.list(List::Nodes(nodes), nodes.len())?;
        self.count(nodes.len())
    }

    pub(super) fn container_pointer(&mut self, container: &Option<ContainerId>) -> Result<()> {
        self.pointer(container.map(|id| Target::Object(ObjectId::Container(id))))
    }

    pub(super) fn v1_container(&mut self, container: &Option<ContainerId>) -> Result<()> {
        match container {
            _ if self.is_v2() => Ok(()),
            Some(id) => self.container(id),
            None => Err(Error::invalid_operation("The effect has no second container, which only v2 can do without")),
        }
    }

    pub(super) fn states(&mut self, states: &'a [StateId]) -> Result<()> {
        self.list(List::States(states), states.len())?;
        self.count(states.len())
    }

    // ---- Objects ----

    pub(super) fn container(&mut self, id: &ContainerId) -> Result<()> {
        let id = *id;
        let container = self.fxr.containers.find(id)?;
        self.charge(1 + container.nodes.len())?;
        self.members.push((self.bw.position(), Target::Object(ObjectId::Container(id))));
        if !container.nodes.is_empty() {
            // For the header of v2
            self.shared.pointers.insert(id, Target::List(self.shared.lists.len()));
        }
        let count = length(container.nodes.len())?;
        self.list(List::Pointers(id, &container.nodes), container.nodes.len())?;
        self.int(&count)?;
        if self.is_v2() {
            self.int(if container.v2_count2 >= 0 { &container.v2_count2 } else { &count })?;
            self.int(&container.v2_unk10)?;
            self.int(&container.v2_unk14)?;
            return self.pointer(container.record.map(|id| Target::Object(ObjectId::Record(id))));
        }

        if let Some(action_data) = container.action_data {
            self.shared.parents.insert(action_data, id);
        }
        self.int(&count)?;
        self.bw.write_bytes(&[container.unk_flag1, container.unk_flag2, container.unk_flag3, 0]);
        self.garbage()?;
        self.pointer(container.action_data.map(|id| Target::Object(ObjectId::ActionData(id))))?;
        self.pointer(container.modifier.map(|id| Target::Object(ObjectId::Modifier(id))))
    }

    fn state(&mut self, id: StateId) -> Result<()> {
        let state = self.fxr.states.find(id)?;
        self.charge(1)?;
        self.members.push((self.bw.position(), Target::Object(ObjectId::State(id))));
        self.pointer((!state.transitions.is_empty()).then_some(Target::Transitions(id)))?;
        self.pointer((!state.actions.is_empty()).then_some(Target::Actions(id)))?;
        self.int(&length(state.transitions.len())?)?;
        self.int(&length(state.actions.len())?)
    }

    fn action_data(&mut self, id: ActionDataId) -> Result<()> {
        let action_data = self.fxr.action_data.find(id)?;
        let type_id = action_data.data.type_id();
        self.int(&type_id)?;
        self.bw.reserve_i32("Size")?;
        self.count(action_data.resources.len())?;
        let numbers = self.bw.position();
        self.varint(&0)?;
        let datas = self.bw.position();
        self.varint(&0)?;
        self.container_pointer(&self.shared.parents.get(&id).copied())?;
        action_data.data.write(self)?;
        if self.fxr.wide {
            self.bw.pad(8)?;
        }
        self.relative.push((numbers, self.bw.position()));
        for resource in &action_data.resources {
            self.int(&resource.unk)?;
        }
        self.relative.push((datas, self.bw.position()));
        for resource in &action_data.resources {
            self.field(&resource.data)?;
        }

        let mut fields = take(&mut self.fields);
        if let Some(order) = field_data_order(type_id, self.fxr.wide) {
            fields.sort_by_key(|(slot, _)| order.iter().position(|&at| at as i64 == *slot).unwrap_or(order.len()));
        }
        for (slot, field) in fields {
            self.relative.push((slot, self.bw.position()));
            field.write(self)?;
        }
        let size = length(self.bw.position() as usize)?;
        self.bw.fill_i32("Size", size)?;
        self.bw.pad(16)
    }

    fn write(&mut self, target: Target) -> Result<()> {
        match target {
            Target::Object(ObjectId::Node(id)) => {
                let node = self.fxr.nodes.find(id)?;
                self.varint(&node.type_id())?;
                node.write(self)
            }
            Target::Object(ObjectId::Container(id)) => self.container(&id),
            Target::Object(ObjectId::ActionData(id)) => self.action_data(id),
            Target::Object(ObjectId::Modifier(id)) => {
                let modifier = self.fxr.modifiers.find(id)?;
                self.int(&modifier.type_id())?;
                modifier.write(self)
            }
            Target::Object(ObjectId::Record(id)) => {
                let record = self.fxr.records.find(id)?;
                if Record::size(record.kind()) != Some(record.data.len()) {
                    return Err(Error::invalid_operation(format!(
                        "{} bytes isn't the size of a record of kind {}",
                        record.data.len(),
                        record.kind()
                    )));
                }
                self.bw.write_bytes(&record.data);
                Ok(())
            }
            // These are written as a part of a list
            Target::Object(ObjectId::State(_) | ObjectId::Transition(_) | ObjectId::Action(_)) => Ok(()),
            Target::Transitions(state) => {
                for &id in &self.fxr.states.find(state)?.transitions {
                    let transition = self.fxr.transitions.find(id)?;
                    self.pointer(transition.target_state.map(|id| Target::Object(ObjectId::State(id))))?;
                    self.node(&transition.evaluator_node)?;
                }
                Ok(())
            }
            Target::Actions(state) => {
                for &id in &self.fxr.states.find(state)?.actions {
                    let action = self.fxr.actions.find(id)?;
                    self.varint(&action.action_type)?;
                    self.container(&action.container)?;
                }
                Ok(())
            }
            Target::List(index) => match &self.shared.lists[index] {
                List::Ints(values) => {
                    self.bw.write_i32s(values);
                    Ok(())
                }
                List::Floats(values) | List::Vectors(values) => {
                    self.bw.write_f32s(values);
                    Ok(())
                }
                List::States(states) => {
                    let states = *states;
                    states.iter().try_for_each(|&id| self.state(id))
                }
                List::Nodes(nodes) | List::Pointers(_, nodes) => {
                    let nodes = *nodes;
                    nodes.iter().try_for_each(|node| self.node(node))
                }
            },
        }
    }
}

fn length(count: usize) -> Result<i32> {
    i32::try_from(count).map_err(|_| Error::invalid_operation("The effect is too large for the format"))
}

fn float3_values(ticks: &[Float3Tick]) -> impl Iterator<Item = f32> + '_ {
    let part = |value: fn(&Float3Tick) -> f32| ticks.iter().map(value);
    part(|t| t.x).chain(part(|t| t.y)).chain(part(|t| t.z))
}

/// A unit that has been written.
struct Written {
    target: Target,
    section: Section,
    /// Counts the roots of a v2 file. Each one's packed nodes are together.
    root: usize,
    bytes: Vec<u8>,
    base: i64,
    fixups: Vec<(i64, Target)>,
    relative: Vec<(i64, i64)>,
    garbage: Vec<i64>,
    members: Vec<(i64, Target)>,
}

/// A unit whose links are being followed.
struct Frame {
    unit: usize,
    next: usize,
    was_packed: bool,
}

/// Follows the references from the root, and writes a unit for each thing it finds.
struct Layout<'a> {
    fxr: &'a Fxr1,
    shared: Shared<'a>,
    /// In the order they were found.
    units: Vec<Written>,
    found: HashSet<Target>,
    stack: Vec<Frame>,
    transitions: VecDeque<Target>,
    /// Container nodes of v2 roots that were met before their root was done. Most are written with it, but not if the
    /// root itself is only reached from there.
    late_roots_141: VecDeque<Target>,
    in_transitions: bool,
    /// How many of the first nodes of a container are packed.
    packed_counts: HashMap<ContainerId, i32>,
    v2_roots_141: HashSet<Target>,
    in_packed: bool,
    root_count: usize,
}

impl<'a> Layout<'a> {
    /// Finds out what goes to the end of a v2 file.
    fn prepare_v2(&mut self) -> Result<()> {
        enum Item {
            Node(NodeId),
            Container(ContainerId, Option<i32>),
        }
        let fxr = self.fxr;
        let mut found = HashSet::new();
        let mut stack: Vec<Item> = fxr.root.map(Item::Node).into_iter().collect();
        while let Some(item) = stack.pop() {
            let mut next = Vec::new();
            match item {
                Item::Container(id, action_type) => {
                    if !found.insert(ObjectId::Container(id)) {
                        continue;
                    }
                    let container = fxr.containers.find(id)?;
                    if action_type.is_some_and(|t| PACKED_ACTION_TYPES.contains(&t)) {
                        let counts = [container.v2_packed_read, container.v2_count2, length(container.nodes.len())?];
                        self.packed_counts
                            .extend(counts.into_iter().find(|&count| count >= 0).map(|count| (id, count)));
                    } else if container.v2_packed_read > 0 {
                        self.packed_counts.insert(id, container.v2_packed_read);
                    }
                    next.extend(container.nodes.iter().flatten().map(|&id| Item::Node(id)));
                }
                Item::Node(id) => {
                    if !found.insert(ObjectId::Node(id)) {
                        continue;
                    }
                    match fxr.nodes.find(id)? {
                        Node::EffectCreateNode133 { container1, states, v2_node, .. } => {
                            next.push(Item::Container(*container1, None));
                            if let Some(id) = *v2_node {
                                self.v2_roots_141.insert(Target::Object(ObjectId::Node(id)));
                                next.push(Item::Node(id));
                            }
                            for &state in states {
                                for &action in &fxr.states.find(state)?.actions {
                                    let action = fxr.actions.find(action)?;
                                    next.push(Item::Container(action.container, Some(action.action_type)));
                                }
                            }
                        }
                        Node::EffectCreateNode134 { nodes, .. } => {
                            next.extend(nodes.iter().flatten().map(|&id| Item::Node(id)));
                        }
                        Node::ContainerNode { container, .. } => next.push(Item::Container(*container, None)),
                        Node::ActionCallNode { container: Some(id), action_type, .. } => {
                            next.push(Item::Container(*id, Some(*action_type)));
                        }
                        Node::EffectCallNode { container: Some(id), .. } => next.push(Item::Container(*id, None)),
                        _ => (),
                    }
                }
            }
            // The first way to a container decides, so these must be taken in order
            stack.extend(next.into_iter().rev());
        }
        Ok(())
    }

    fn section(&self, target: Target) -> Result<Section> {
        Ok(match target {
            Target::Object(ObjectId::Node(id)) => match self.fxr.nodes.find(id)? {
                _ if self.units.is_empty() => Section::Root,
                Node::EffectCreateNode133 { .. } => Section::Root,
                _ => Section::Node,
            },
            Target::Object(ObjectId::ActionData(_)) => Section::ActionData,
            // Those of kind 1 are aligned
            Target::Object(ObjectId::Record(id)) if self.fxr.records.find(id)?.kind() != 0 => Section::Late,
            Target::Object(ObjectId::Modifier(id)) => match self.fxr.modifiers.find(id)? {
                Modifier::FxModifier1MoveEffect { .. } => Section::Late,
                _ => Section::Data,
            },
            Target::Object(ObjectId::Container(_)) => Section::Container,
            Target::Transitions(_) => Section::Transition,
            Target::Actions(_) => Section::Action,
            Target::Object(_) => Section::Data,
            Target::List(index) => match self.shared.lists[index] {
                List::Ints(_) | List::Floats(_) => Section::Data,
                List::Vectors(_) => Section::Late,
                List::States(_) => Section::State,
                List::Nodes(_) | List::Pointers(..) => Section::NodePointer,
            },
        })
    }

    /// The section of something packed.
    fn packed_section(&self, target: Target, section: Section) -> Result<Section> {
        Ok(match target {
            Target::Object(ObjectId::Node(id)) => match self.fxr.nodes.find(id)? {
                Node::ColorNode15 { .. } | Node::Color2Node83 { .. } | Node::ColorWrapNode84 { .. } => {
                    Section::PackedColor
                }
                _ => Section::PackedNode,
            },
            Target::Object(_) => section,
            Target::Transitions(_) | Target::Actions(_) => Section::PackedData,
            Target::List(index) => match self.shared.lists[index] {
                List::Vectors(_) => Section::PackedLate,
                List::Pointers(..) => section,
                _ => Section::PackedData,
            },
        })
    }

    /// Whether a reference is in a container's list, and to a packed node.
    fn is_packed(&self, reference: Option<(Target, i64)>) -> bool {
        let Some((Target::List(list), at)) = reference else { return false };
        let List::Pointers(container, _) = self.shared.lists[list] else { return false };
        let index = at / if self.fxr.wide { 8 } else { 4 };
        self.packed_counts.get(&container).is_some_and(|&count| index < i64::from(count))
    }

    /// Writes a unit, and puts it on the stack to follow its links. The reference to it is in a unit, at an offset.
    fn start(&mut self, target: Target, reference: Option<(Target, i64)>) -> Result<()> {
        let mut section = self.section(target)?;
        if self.fxr.wide && self.in_transitions && section == Section::Node {
            section = Section::Evaluator;
        }
        let was_packed = self.in_packed;
        if self.fxr.version == 2 {
            if matches!(target, Target::Object(ObjectId::Node(_))) && self.is_packed(reference) {
                self.in_packed = true;
            }
            if self.in_packed {
                section = self.packed_section(target, section)?;
            } else if self.v2_roots_141.contains(&target) {
                section = Section::V2Root141;
            } else if let (Target::List(index), Some((parent, _))) = (target, reference) {
                if matches!(self.shared.lists[index], List::Pointers(..)) && self.v2_roots_141.contains(&parent) {
                    section = Section::V2RootList;
                }
            }
            if matches!(target, Target::Object(ObjectId::Node(id)) if self.v2_root(id).is_some()) {
                self.root_count += 1;
            }
        }

        self.found.insert(target);
        let mut unit = Unit::new(self.fxr, take(&mut self.shared));
        unit.write(target)?;
        self.shared = unit.shared;
        self.stack.push(Frame { unit: self.units.len(), next: 0, was_packed });
        self.units.push(Written {
            target,
            section,
            root: self.root_count.max(1),
            bytes: unit.bw.finish()?,
            base: 0,
            fixups: unit.fixups,
            relative: unit.relative,
            garbage: unit.garbage,
            members: unit.members,
        });
        Ok(())
    }

    /// The container node of a root, if the node is a root: empty if it has none.
    fn v2_root(&self, id: NodeId) -> Option<Option<NodeId>> {
        match self.fxr.nodes.get(id) {
            Some(Node::EffectCreateNode133 { v2_node, .. }) => Some(*v2_node),
            _ => None,
        }
    }

    /// Writes a unit and all it leads to, except what is put off.
    fn write_all(&mut self, target: Target) -> Result<()> {
        if self.found.contains(&target) {
            return Ok(());
        }
        self.start(target, None)?;
        while let Some(frame) = self.stack.last_mut() {
            let unit = &self.units[frame.unit];
            let parent = unit.target;
            if let Some(&(at, target)) = unit.fixups.get(frame.next) {
                frame.next += 1;
                // A state is written with its root's list, and action data only refers back to its container
                let is_followed = !matches!(target, Target::Object(ObjectId::State(_)))
                    && !matches!(parent, Target::Object(ObjectId::ActionData(_)));
                if self.found.contains(&target) || !is_followed {
                    continue;
                }
                if let Target::Transitions(_) = target {
                    self.transitions.push_back(target);
                // A root writes its container node itself, last
                } else if self.v2_roots_141.contains(&target) {
                    self.late_roots_141.push_back(target);
                } else {
                    self.start(target, Some((parent, at)))?;
                }
                continue;
            }

            self.in_packed = frame.was_packed;
            self.stack.pop();
            // A root's container node comes right after everything else of it
            if let (2, Target::Object(ObjectId::Node(id))) = (self.fxr.version, parent) {
                if let Some(Some(node)) = self.v2_root(id) {
                    let node = Target::Object(ObjectId::Node(node));
                    if !self.found.contains(&node) {
                        self.start(node, Some((parent, 0)))?;
                    }
                }
            }
        }
        Ok(())
    }
}

/// Where a unit goes: a v2 file ends with each root's packed nodes and container node, and then all the packed colours.
/// With more than 10,000 roots the colours come before the last ones.
fn section_order(fxr: &Fxr1, unit: &Written) -> usize {
    let rank = unit.section.rank(fxr.version, fxr.wide);
    match unit.section {
        Section::PackedNode | Section::V2Root141 => unit.root * 100 + rank,
        Section::PackedLate | Section::PackedColor => 1_000_000 + rank,
        _ => rank,
    }
}

/// The alignment of a unit, by what it is and where.
fn unit_align(fxr: &Fxr1, unit: &Written, lists: &[List]) -> i64 {
    match (unit.section, unit.target) {
        (Section::Late | Section::ActionData | Section::PackedLate, _) => 16,
        (_, Target::Object(ObjectId::Node(_))) if fxr.wide => 8,
        (_, Target::List(list)) if fxr.wide && matches!(lists[list], List::Nodes(_) | List::Pointers(..)) => 8,
        _ => 4,
    }
}

fn write_at(bw: &mut Writer, slot: i64, value: i32) -> Result<()> {
    bw.step_in(slot)?;
    bw.write_i32(value);
    bw.step_out()
}

/// Many times more than an effect has if each object is written once.
fn most_items(fxr: &Fxr1) -> usize {
    let nodes = fxr.containers.iter().map(|(_, container)| 1 + container.nodes.len());
    let actions = fxr.states.iter().map(|(_, state)| 1 + state.actions.len());
    let items = nodes.chain(actions).fold(1000usize, usize::saturating_add);
    items.saturating_mul(64)
}

pub(super) fn write(fxr: &Fxr1, bw: &mut Writer) -> Result<()> {
    bw.write_ascii("FXR\0", false);
    bw.big_endian = fxr.big_endian;
    bw.write_i32(if fxr.version == 2 { 0x20000 } else { 0x10000 });
    bw.varint_long = fxr.wide;
    let root_slot = bw.position();
    // 0 for now, or if there is no root
    bw.write_varint(0);
    bw.reserve_i32("OffsetToTable")?;
    bw.reserve_i32("TablePointerCount")?;
    bw.reserve_i32("TableFXNodeCount")?;
    bw.write_i32(fxr.unk1);
    let v2_list_slot = bw.position();
    bw.write_i32(if fxr.version == 2 { 0 } else { fxr.unk2 });
    bw.pad(16)?;

    let mut layout = Layout {
        fxr,
        shared: Shared { items_left: most_items(fxr), ..Shared::default() },
        units: Vec::new(),
        found: HashSet::new(),
        stack: Vec::new(),
        transitions: VecDeque::new(),
        late_roots_141: VecDeque::new(),
        in_transitions: false,
        packed_counts: HashMap::new(),
        v2_roots_141: HashSet::new(),
        in_packed: false,
        root_count: 0,
    };
    if fxr.version == 2 {
        layout.prepare_v2()?;
    }
    if let Some(root) = fxr.root {
        layout.write_all(Target::Object(ObjectId::Node(root)))?;
    }
    layout.in_transitions = true;
    while let Some(target) = layout.transitions.pop_front() {
        layout.write_all(target)?;
    }
    layout.in_transitions = false;
    while let Some(target) = layout.late_roots_141.pop_front() {
        layout.write_all(target)?;
    }
    let Layout { mut units, shared, .. } = layout;

    units.sort_by_key(|unit| section_order(fxr, unit));
    let mut offsets: HashMap<Target, i64> = HashMap::new();
    let mut previous = None;
    for unit in &mut units {
        if previous != Some(unit.section) {
            bw.pad(unit.section.align())?;
        }
        previous = Some(unit.section);
        bw.pad(unit_align(fxr, unit, &shared.lists))?;
        unit.base = bw.position();
        bw.write_bytes(&take(&mut unit.bytes));
        offsets.insert(unit.target, unit.base);
        for &(at, member) in &unit.members {
            offsets.entry(member).or_insert(unit.base + at);
        }
    }

    let offset_of = |target: Target| match offsets.get(&target) {
        Some(&offset) => length(offset as usize),
        None => Err(Error::invalid_operation(format!("{target:?} is referred to, but isn't a part of the effect"))),
    };
    let mut pointers = Vec::new();
    let mut nodes = Vec::new();
    for unit in &units {
        for &(at, value) in &unit.relative {
            write_at(bw, unit.base + at, length((unit.base + value) as usize)?)?;
            pointers.push(unit.base + at);
        }
        for &(at, target) in &unit.fixups {
            write_at(bw, unit.base + at, offset_of(target)?)?;
            pointers.push(unit.base + at);
        }
        if let Target::Object(ObjectId::Node(_)) = unit.target {
            nodes.push(unit.base);
        }
    }
    if let Some(root) = fxr.root {
        write_at(bw, root_slot, offset_of(Target::Object(ObjectId::Node(root)))?)?;
        pointers.push(root_slot);
    }
    if let Some(list) = v2_root_list(fxr, &shared) {
        write_at(bw, v2_list_slot, offset_of(list)?)?;
    }

    bw.pad(16)?;
    let table = length(bw.position() as usize)?;
    bw.fill_i32("OffsetToTable", table)?;
    bw.fill_i32("TablePointerCount", length(pointers.len())?)?;
    bw.fill_i32("TableFXNodeCount", length(nodes.len())?)?;
    pointers.sort_unstable();
    nodes.sort_unstable();
    let mut garbage: Vec<i64> = units.iter().flat_map(|unit| unit.garbage.iter().map(|at| unit.base + at)).collect();
    garbage.push(root_slot + 4);
    for &offset in pointers.iter().chain(&nodes) {
        bw.write_i32(length(offset as usize)?);
        if fxr.wide {
            garbage.push(bw.position());
            bw.write_u32(0);
        }
    }

    if fxr.wide {
        for slot in garbage {
            if let Some(&value) = fxr.garbage.get(&slot) {
                bw.step_in(slot)?;
                bw.write_u32(value);
                bw.step_out()?;
            }
        }
    }
    Ok(())
}

/// The list of nodes of the first root's container node, which a v2 header has the offset of.
fn v2_root_list(fxr: &Fxr1, shared: &Shared) -> Option<Target> {
    if fxr.version != 2 {
        return None;
    }
    let first = match fxr.nodes.get(fxr.root?)? {
        Node::EffectCreateNode134 { nodes, .. } => {
            let nodes = nodes.iter().flatten().filter_map(|&id| fxr.nodes.get(id));
            nodes.into_iter().find(|node| matches!(node, Node::EffectCreateNode133 { .. }))?
        }
        node => node,
    };
    let Node::EffectCreateNode133 { v2_node: Some(node), .. } = first else { return None };
    let Node::ContainerNode { container, .. } = fxr.nodes.get(*node)? else { return None };
    shared.pointers.get(container).copied()
}
