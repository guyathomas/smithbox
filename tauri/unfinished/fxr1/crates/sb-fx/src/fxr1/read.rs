use super::links::Links;
use super::*;
use sb_io::Error;
use std::collections::HashMap;
use std::mem::{size_of, take};

/// A file may take up this much memory, and this many times its size.
const MEMORY_BASE: usize = 1 << 18;
const MEMORY_FACTOR: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Node,
    Container,
    State,
    Transition,
    Action,
    ActionData,
    Modifier,
    Record,
}

impl ObjectId {
    fn kind(self) -> Kind {
        match self {
            Self::Node(_) => Kind::Node,
            Self::Container(_) => Kind::Container,
            Self::State(_) => Kind::State,
            Self::Transition(_) => Kind::Transition,
            Self::Action(_) => Kind::Action,
            Self::ActionData(_) => Kind::ActionData,
            Self::Modifier(_) => Kind::Modifier,
            Self::Record(_) => Kind::Record,
        }
    }
}

/// A reference that was read, to an object that may not have been yet.
#[derive(Debug, Clone, Copy)]
struct Link {
    kind: Kind,
    /// 0 for none.
    offset: i64,
    /// Where the reference itself is, if it is in a container's list: those count as objects too.
    pointer: Option<i64>,
    can_be_empty: bool,
}

/// Reads values. References are noted as links, in the order `map_links` goes through them, and left empty.
pub(super) struct Source<'r, 'a> {
    br: &'r mut Reader<'a>,
    version: i32,
    garbage: BTreeMap<i64, u32>,
    links: Vec<Link>,
    /// How much more memory may be used. Lists can overlap in a damaged file, so a small one could fill up a lot.
    memory: usize,
}

impl Source<'_, '_> {
    fn is_v2(&self) -> bool {
        self.version == 2
    }

    fn charge(&mut self, count: usize, size: usize) -> Result<()> {
        let left = count.checked_mul(size).and_then(|used| self.memory.checked_sub(used));
        self.memory = left.ok_or_else(|| Error::invalid_data("The effect's objects overlap too much"))?;
        Ok(())
    }

    /// Checks the count of a list whose items take up this much memory.
    fn list(&mut self, count: i32, size: usize) -> Result<usize> {
        let count = usize::try_from(count).map_err(|_| Error::invalid_data(format!("Negative count: {count}")))?;
        self.charge(count, size)?;
        Ok(count)
    }

    /// The upper half of a 64-bit value.
    pub(super) fn garbage(&mut self) -> Result<()> {
        if self.br.varint_long {
            let at = self.br.position();
            let value = if self.is_v2() { self.br.read_u32()? } else { self.br.assert_u32(&[0, 0xCDCDCDCD])? };
            if value != 0 {
                self.garbage.insert(at, value);
            }
        }
        Ok(())
    }

    fn assert_varint(&mut self, value: i32) -> Result<()> {
        self.br.assert_i32(&[value])?;
        self.garbage()
    }

    // ---- Constants ----

    pub(super) fn zero(&mut self) -> Result<()> {
        self.br.assert_i32(&[0]).map(drop)
    }

    pub(super) fn short_zero(&mut self) -> Result<()> {
        self.br.assert_i16(&[0]).map(drop)
    }

    pub(super) fn wide_zero(&mut self) -> Result<()> {
        if self.br.varint_long {
            self.zero()?;
        }
        Ok(())
    }

    pub(super) fn varint_zero(&mut self) -> Result<()> {
        self.assert_varint(0)
    }

    pub(super) fn varint_one(&mut self) -> Result<()> {
        self.assert_varint(1)
    }

    pub(super) fn v1_zeros(&mut self) -> Result<()> {
        if !self.is_v2() {
            for _ in 0..7 {
                self.assert_varint(0)?;
            }
        }
        Ok(())
    }

    // ---- Numbers ----

    pub(super) fn byte(&mut self) -> Result<u8> {
        self.br.read_u8()
    }

    pub(super) fn short(&mut self) -> Result<i16> {
        self.br.read_i16()
    }

    pub(super) fn int(&mut self) -> Result<i32> {
        self.br.read_i32()
    }

    pub(super) fn wide_int(&mut self) -> Result<i32> {
        if self.br.varint_long {
            self.int()
        } else {
            Ok(0)
        }
    }

    /// 32 bits even where values are wide: the upper half isn't part of it.
    pub(super) fn varint(&mut self) -> Result<i32> {
        let value = self.br.read_i32()?;
        self.garbage()?;
        Ok(value)
    }

    pub(super) fn wide_varint(&mut self) -> Result<i32> {
        if self.br.varint_long {
            self.varint()
        } else {
            Ok(0)
        }
    }

    pub(super) fn v1_varint(&mut self) -> Result<i32> {
        if self.is_v2() {
            Ok(0)
        } else {
            self.varint()
        }
    }

    pub(super) fn v2_varint(&mut self) -> Result<i32> {
        if self.is_v2() {
            self.varint()
        } else {
            Ok(0)
        }
    }

    pub(super) fn single(&mut self) -> Result<f32> {
        self.br.read_f32()
    }

    pub(super) fn varint_single(&mut self) -> Result<f32> {
        let value = self.br.read_f32()?;
        self.garbage()?;
        Ok(value)
    }

    pub(super) fn singles(&mut self) -> Result<[f32; 8]> {
        let mut values = [0.0; 8];
        for value in &mut values {
            *value = self.br.read_f32()?;
        }
        Ok(values)
    }

    pub(super) fn ints(&mut self) -> Result<Vec<i32>> {
        let offset = self.varint()?;
        let count = self.varint()?;
        let count = self.list(count, size_of::<i32>())?;
        self.br.get_i32s(offset.into(), count)
    }

    // ---- Keys ----

    /// Reads the keys' times, and `parts` values of each. A negative count is an empty list here.
    fn keys(&mut self, tick_size: usize, parts: usize) -> Result<(Vec<f32>, Vec<f32>)> {
        let (times, value_offset, count) = self.key_times(tick_size, true)?;
        // Read only if there are any: the offset of an empty list can be anything
        Ok((times, self.br.get_f32s(value_offset, count * parts)?))
    }

    fn key_times(&mut self, tick_size: usize, allow_negative: bool) -> Result<(Vec<f32>, i64, usize)> {
        let time_offset = self.varint()?;
        let value_offset = self.varint()?;
        let count = self.varint()?;
        let count = self.list(if allow_negative { count.max(0) } else { count }, tick_size)?;
        Ok((self.br.get_f32s(time_offset.into(), count)?, value_offset.into(), count))
    }

    pub(super) fn int_ticks(&mut self) -> Result<Vec<IntTick>> {
        let (times, value_offset, count) = self.key_times(size_of::<IntTick>(), true)?;
        let values = self.br.get_i32s(value_offset, count)?;
        Ok(times.iter().zip(values).map(|(&time, value)| IntTick { time, value }).collect())
    }

    pub(super) fn float_ticks(&mut self) -> Result<Vec<FloatTick>> {
        let (times, values) = self.keys(size_of::<FloatTick>(), 1)?;
        Ok(float_ticks(&times, &values))
    }

    pub(super) fn float3_ticks(&mut self) -> Result<Vec<Float3Tick>> {
        let (times, values) = self.keys(size_of::<Float3Tick>(), 3)?;
        Ok(float3_ticks(&times, &values))
    }

    pub(super) fn color_ticks(&mut self) -> Result<Vec<ColorTick>> {
        let (times, values) = self.keys(size_of::<ColorTick>(), 4)?;
        Ok(times.iter().zip(values.as_chunks().0).map(|(&time, v)| ColorTick::new(time, v)).collect())
    }

    pub(super) fn color3_ticks(&mut self) -> Result<Vec<Color3Tick>> {
        let (times, values) = self.keys(size_of::<Color3Tick>(), 12)?;
        Ok(times.iter().zip(values.as_chunks().0).map(|(&time, v)| Color3Tick::new(time, v)).collect())
    }

    /// Unlike in the other sequences, the parts of a key are together.
    pub(super) fn ranged_float3_ticks(&mut self) -> Result<RangedFloat3Ticks> {
        let (times, value_offset, count) = self.key_times(size_of::<Float3Tick>(), false)?;
        let values = self.br.get_f32s(value_offset, count * 3 + 2)?;
        let (keys, range) = values.split_at(count * 3);
        let ticks = times.iter().zip(keys.as_chunks().0).map(|(&time, &[x, y, z])| Float3Tick { time, x, y, z });
        Ok(RangedFloat3Ticks { ticks: ticks.collect(), min: range[0], max: range[1] })
    }

    pub(super) fn ranged_color3_ticks(&mut self) -> Result<RangedColor3Ticks> {
        let (times, value_offset, count) = self.key_times(size_of::<Color3Tick>(), false)?;
        let values = self.br.get_f32s(value_offset, count * 12 + 8)?;
        let (keys, rest) = values.split_at(count * 12);
        let ticks = times.iter().zip(keys.as_chunks().0).map(|(&time, v)| Color3Tick::new(time, v)).collect();
        let mut range = [0.0; 8];
        range.copy_from_slice(rest);
        Ok(RangedColor3Ticks { ticks, range })
    }

    pub(super) fn direct_float_ticks(&mut self) -> Result<Vec<FloatTick>> {
        let count = self.int()?;
        let count = self.list(count, size_of::<FloatTick>())?;
        Ok(float_ticks(&self.br.read_f32s(count)?, &self.br.read_f32s(count)?))
    }

    pub(super) fn direct_float3_ticks(&mut self) -> Result<Vec<Float3Tick>> {
        let count = self.int()?;
        let count = self.list(count, size_of::<Float3Tick>())?;
        Ok(float3_ticks(&self.br.read_f32s(count)?, &self.br.read_f32s(count * 3)?))
    }

    // ---- Values of actions ----

    pub(super) fn field(&mut self) -> Result<Field> {
        let type_id = self.varint()?;
        let offset = self.varint()?;
        self.br.step_in(offset.into());
        let field = Field::read(self, type_id)?;
        self.br.step_out()?;
        Ok(field)
    }

    pub(super) fn extra_nodes(&mut self) -> Result<Option<Ds1rExtraNodes>> {
        self.br.varint_long.then(|| Ds1rExtraNodes::read(self)).transpose()
    }

    // ---- References ----

    fn link(&mut self, kind: Kind, offset: i64) {
        self.links.push(Link { kind, offset, pointer: None, can_be_empty: true });
    }

    /// An object that is right here, or in a list of objects.
    fn embedded(&mut self, kind: Kind, offset: i64) {
        self.links.push(Link { kind, offset, pointer: None, can_be_empty: false });
    }

    pub(super) fn node(&mut self) -> Result<Option<NodeId>> {
        let offset = self.varint()?;
        self.link(Kind::Node, offset.into());
        Ok(None)
    }

    pub(super) fn v2_node(&mut self) -> Result<Option<NodeId>> {
        if self.is_v2() {
            self.node()
        } else {
            self.link(Kind::Node, 0);
            Ok(None)
        }
    }

    pub(super) fn nodes(&mut self) -> Result<Vec<Option<NodeId>>> {
        let offset = self.varint()?;
        let count = self.varint()?;
        let count = self.list(count, size_of::<Link>())?;
        self.br.step_in(offset.into());
        for _ in 0..count {
            self.node()?;
        }
        self.br.step_out()?;
        Ok(vec![None; count])
    }

    fn container_size(&self) -> i64 {
        match (self.br.varint_long, self.is_v2()) {
            (true, true) => 32,
            (true, false) => 40,
            (false, _) => 24,
        }
    }

    pub(super) fn container(&mut self) -> Result<ContainerId> {
        self.embedded(Kind::Container, self.br.position());
        self.br.skip(self.container_size());
        Ok(Id::new(0))
    }

    pub(super) fn v1_container(&mut self) -> Result<Option<ContainerId>> {
        if self.is_v2() {
            self.link(Kind::Container, 0);
            Ok(None)
        } else {
            self.container().map(Some)
        }
    }

    pub(super) fn container_pointer(&mut self) -> Result<Option<ContainerId>> {
        let offset = self.varint()?;
        self.link(Kind::Container, offset.into());
        Ok(None)
    }

    /// Links to a list of objects.
    fn embedded_list<T>(&mut self, kind: Kind, offset: i32, count: i32, size: i64) -> Result<Vec<Id<T>>> {
        let count = self.list(count, size_of::<Link>())?;
        for i in 0..count {
            self.embedded(kind, i64::from(offset) + i as i64 * size);
        }
        Ok(vec![Id::new(0); count])
    }

    pub(super) fn states(&mut self) -> Result<Vec<StateId>> {
        let offset = self.varint()?;
        // A negative count is an empty list here
        let count = self.varint()?.max(0);
        self.embedded_list(Kind::State, offset, count, if self.br.varint_long { 24 } else { 16 })
    }

    // ---- Objects ----

    fn read_node(&mut self) -> Result<Node> {
        let type_id = self.varint()?;
        Node::read(self, type_id)
    }

    fn read_container(&mut self) -> Result<Container> {
        let mut container = Container::default();
        let offset = self.varint()?;
        let count = self.int()?;
        let (action_data, modifier, record);
        if self.is_v2() {
            let count2 = self.int()?;
            container.v2_count2 = if count2 == count { -1 } else { count2 };
            container.v2_unk10 = self.int()?;
            container.v2_unk14 = self.int()?;
            (action_data, modifier, record) = (0, 0, self.varint()?);
        } else {
            self.br.assert_i32(&[count])?;
            container.unk_flag1 = self.byte()?;
            container.unk_flag2 = self.byte()?;
            container.unk_flag3 = self.byte()?;
            self.br.assert_u8(&[0])?;
            self.garbage()?;
            (action_data, modifier, record) = (self.varint()?, self.varint()?, 0);
        }

        let count = self.list(count, size_of::<Link>())?;
        self.br.step_in(offset.into());
        for _ in 0..count {
            let pointer = self.br.position();
            let offset = self.varint()?;
            self.links.push(Link {
                kind: Kind::Node,
                offset: offset.into(),
                pointer: Some(pointer),
                can_be_empty: true,
            });
        }
        self.br.step_out()?;
        container.nodes = vec![None; count];
        self.link(Kind::ActionData, action_data.into());
        self.link(Kind::Modifier, modifier.into());
        self.link(Kind::Record, record.into());
        Ok(container)
    }

    fn read_state(&mut self) -> Result<State> {
        let transitions = self.varint()?;
        let actions = self.varint()?;
        let transition_count = self.int()?;
        let action_count = self.int()?;
        let (transition_size, action_size) = if self.br.varint_long { (16, 8) } else { (8, 4) };
        Ok(State {
            transitions: self.embedded_list(Kind::Transition, transitions, transition_count, transition_size)?,
            actions: self.embedded_list(Kind::Action, actions, action_count, action_size + self.container_size())?,
        })
    }

    fn read_transition(&mut self) -> Result<Transition> {
        let target_state = self.varint()?;
        self.link(Kind::State, target_state.into());
        Ok(Transition { target_state: None, evaluator_node: self.node()? })
    }

    fn read_action(&mut self) -> Result<Action> {
        Ok(Action { action_type: self.varint()?, container: self.container()? })
    }

    fn read_action_data(&mut self) -> Result<ActionData> {
        let type_id = self.int()?;
        let _size = self.int()?;
        let count = self.varint()?;
        let numbers = self.varint()?;
        let datas = self.varint()?;
        let parent_container = self.container_pointer()?;
        let data = ActionParams::read(self, type_id)?;

        let count = self.list(count, size_of::<ResourceEntry>())?;
        let numbers = self.br.get_i32s(numbers.into(), count)?;
        self.br.step_in(datas.into());
        let resources = numbers.into_iter().map(|unk| Ok(ResourceEntry { unk, data: self.field()? }));
        let resources = resources.collect::<Result<_>>()?;
        self.br.step_out()?;
        self.charge(1, size_of::<Particle3DActionData108>())?;
        Ok(ActionData { parent_container, resources, data })
    }

    fn read_modifier(&mut self) -> Result<Modifier> {
        let type_id = self.int()?;
        Modifier::read(self, type_id)
    }

    fn read_record(&mut self) -> Result<Record> {
        let size = match self.br.get_i32(self.br.position())? {
            0 => 8,
            1 => 48,
            kind => return Err(Error::unsupported(format!("FXR v2 record kind {kind} isn't known"))),
        };
        Ok(Record { data: self.br.read_bytes(size)?.to_vec() })
    }
}

fn float_ticks(times: &[f32], values: &[f32]) -> Vec<FloatTick> {
    times.iter().zip(values).map(|(&time, &value)| FloatTick { time, value }).collect()
}

/// Every key's value comes first, then every in tangent and every out tangent.
fn float3_ticks(times: &[f32], values: &[f32]) -> Vec<Float3Tick> {
    let count = times.len();
    let ticks = times.iter().enumerate();
    ticks.map(|(i, &time)| Float3Tick { time, x: values[i], y: values[count + i], z: values[2 * count + i] }).collect()
}

/// What is known to be at an offset.
enum Found {
    Object(ObjectId),
    /// A reference in a container's list of nodes, and the node, once all that it refers to has been read.
    Pointer(Option<ObjectId>),
}

/// An object whose links are being followed.
struct Frame {
    object: FrameObject,
    links: std::vec::IntoIter<Link>,
    resolved: Vec<Option<ObjectId>>,
    /// The reference in a container's list that led here.
    pointer: Option<i64>,
}

enum FrameObject {
    Known(ObjectId),
    /// These become known only after their parent has been read. One that is reached from there again, before that, is
    /// read twice.
    ActionData(i64, ActionData),
}

/// Follows the references depth first, as the objects' order in the lists depends on it. With a stack of its own, since
/// each object can lead to another.
struct Graph<'r, 'a> {
    source: Source<'r, 'a>,
    fxr: Fxr1,
    found: HashMap<i64, Found>,
    node_offsets: Vec<i64>,
    stack: Vec<Frame>,
}

impl Graph<'_, '_> {
    fn follow(&mut self, root: Link) -> Result<Option<ObjectId>> {
        // None if a frame was put on the stack instead
        let mut result = self.resolve(root)?;
        while let Some(frame) = self.stack.last_mut() {
            if let Some(object) = result.take() {
                frame.resolved.push(object);
            }
            result = match frame.links.next() {
                Some(link) => self.resolve(link)?,
                None => self.stack.pop().map(|frame| self.complete(frame)),
            };
        }
        Ok(result.flatten())
    }

    fn resolve(&mut self, link: Link) -> Result<Option<Option<ObjectId>>> {
        if let Some(at) = link.pointer {
            match self.found.get(&at) {
                // A reference that is still being followed has no node yet, so in a loop it is lost
                Some(Found::Pointer(node)) => return Ok(Some(*node)),
                Some(Found::Object(_)) => return Err(wrong_object(at)),
                None if at == 0 => return Err(wrong_object(at)),
                None => self.found.insert(at, Found::Pointer(None)),
            };
        }
        let object = if link.offset == 0 && link.can_be_empty {
            None
        } else {
            match self.found.get(&link.offset) {
                Some(Found::Object(id)) if id.kind() == link.kind => Some(*id),
                None if link.offset != 0 => {
                    self.start(link)?;
                    return Ok(None);
                }
                _ => return Err(wrong_object(link.offset)),
            }
        };
        if let Some(at) = link.pointer {
            self.found.insert(at, Found::Pointer(object));
        }
        Ok(Some(object))
    }

    /// Reads an object, and puts it on the stack to follow its links.
    fn start(&mut self, link: Link) -> Result<()> {
        let source = &mut self.source;
        source.charge(1, size_of::<Node>() + size_of::<Frame>())?;
        source.br.set_position(link.offset);
        source.links.clear();
        let object = match link.kind {
            Kind::Node => {
                self.node_offsets.push(link.offset);
                ObjectId::Node(self.fxr.nodes.push(source.read_node()?))
            }
            Kind::Container => ObjectId::Container(self.fxr.containers.push(source.read_container()?)),
            Kind::State => ObjectId::State(self.fxr.states.push(source.read_state()?)),
            Kind::Transition => ObjectId::Transition(self.fxr.transitions.push(source.read_transition()?)),
            Kind::Action => ObjectId::Action(self.fxr.actions.push(source.read_action()?)),
            Kind::Modifier => ObjectId::Modifier(self.fxr.modifiers.push(source.read_modifier()?)),
            Kind::Record => ObjectId::Record(self.fxr.records.push(source.read_record()?)),
            Kind::ActionData => {
                let data = source.read_action_data()?;
                self.push(FrameObject::ActionData(link.offset, data), link.pointer);
                return Ok(());
            }
        };
        self.found.insert(link.offset, Found::Object(object));
        self.push(FrameObject::Known(object), link.pointer);
        Ok(())
    }

    fn push(&mut self, object: FrameObject, pointer: Option<i64>) {
        let links = take(&mut self.source.links);
        let resolved = Vec::with_capacity(links.len());
        self.stack.push(Frame { object, links: links.into_iter(), resolved, pointer });
    }

    /// Fills in the references of an object once all of them have been followed.
    fn complete(&mut self, frame: Frame) -> Option<ObjectId> {
        let mut resolved = frame.resolved.into_iter();
        let mut next = |_| resolved.next().flatten();
        let object = match frame.object {
            FrameObject::Known(id) => {
                self.fxr.map_links(id, next);
                id
            }
            FrameObject::ActionData(offset, mut data) => {
                data.map_links(&mut next);
                let id = ObjectId::ActionData(self.fxr.action_data.push(data));
                self.found.entry(offset).or_insert(Found::Object(id));
                id
            }
        };
        if let (2, ObjectId::Container(id)) = (self.fxr.version, object) {
            let container = &mut self.fxr.containers[id];
            let is_packed = |node: &Option<NodeId>| {
                node.is_some_and(|node| self.node_offsets[node.index()] > i64::from(self.fxr.unk2))
            };
            // Kept, since a few files don't pack the nodes of an action type the others do
            container.v2_packed_read = container.nodes.iter().take_while(|node| is_packed(node)).count() as i32;
        }
        if let Some(at) = frame.pointer {
            self.found.insert(at, Found::Pointer(Some(object)));
        }
        Some(object)
    }
}

fn wrong_object(offset: i64) -> Error {
    Error::invalid_data(format!("The object at 0x{offset:X} isn't of the kind that is referred to"))
}

pub(super) fn read(br: &mut Reader) -> Result<Fxr1> {
    br.assert_ascii(&["FXR\0"])?;
    let version = br.assert_i32(&[0x10000, 0x100, 0x20000])?;
    let mut fxr = Fxr1 { version: if version == 0x20000 { 2 } else { 1 }, ..Fxr1::default() };
    fxr.big_endian = version == 0x100;
    br.big_endian = fxr.big_endian;
    fxr.wide = matches!(br.get_u32(0xC)?, 0 | 0xCDCDCDCD);
    br.varint_long = fxr.wide;

    let memory = br.data().len().saturating_mul(MEMORY_FACTOR).saturating_add(MEMORY_BASE);
    let mut source = Source { br, version: fxr.version, garbage: BTreeMap::new(), links: Vec::new(), memory };
    let root = source.varint()?;
    let pointer_table = source.int()?;
    let pointer_count = source.int()?;
    let _node_count = source.int()?;
    fxr.unk1 = source.int()?;
    fxr.unk2 = source.int()?;

    // Only for the garbage. The table of nodes after it isn't read, so there any would be lost
    let pointer_count = source.list(pointer_count, size_of::<i64>())?;
    source.br.step_in(pointer_table.into());
    for _ in 0..pointer_count {
        source.varint()?;
    }
    source.br.step_out()?;

    let mut graph = Graph { source, fxr, found: HashMap::new(), node_offsets: Vec::new(), stack: Vec::new() };
    let root = graph.follow(Link { kind: Kind::Node, offset: root.into(), pointer: None, can_be_empty: true })?;
    let Graph { source, mut fxr, .. } = graph;
    fxr.garbage = source.garbage;
    fxr.root = match root {
        Some(ObjectId::Node(id)) => Some(id),
        _ => None,
    };
    Ok(fxr)
}
