use super::{text, PackfileSource, CLASS_NAMES, DATA, MAGIC_0, MAGIC_1, TYPES};
use crate::reflection::{ArrayShape, IntStorage, Type, TypeKind, TypeRegistry};
use crate::value::{Items, ObjectGraph, ObjectId, Record, Value};
use sb_io::{Error, Quaternion, Result, Vector4, Writer};
use std::collections::{HashMap, HashSet, VecDeque};

const SECTION_ORDER: [&str; 3] = [CLASS_NAMES, TYPES, DATA];

/// Writes a packfile. With a source, the header, pointer size, byte order, class-name section and `__types__` section
/// are the source's. Without one it is a 64-bit little-endian hk_2014 packfile, as DS3, BB, DS2S and SDT use.
///
/// `preserve` is off only to write what HKX2 did: the source is ignored, and what the objects keep of the file they
/// were read from (unserialized members, array flags) is written as zeroes or defaults.
pub fn write(
    objects: &ObjectGraph,
    root: ObjectId,
    source: Option<&PackfileSource>,
    preserve: bool,
) -> Result<Vec<u8>> {
    let source = source.filter(|_| preserve);
    let mut state = State::new(objects, source, preserve);
    let root_name = class_name(state.registry, state.get(root)?);
    state.write_objects(root)?;
    let State { data, mut names, local_fixups, global_fixups, virtual_fixups, order, sections, .. } = state;

    names.bytes.resize(names.bytes.len().next_multiple_of(16), 0xFF);
    let big_endian = data.big_endian;
    let mut bw = Writer::new(big_endian);
    match source {
        Some(source) => {
            // The header as it was read, with the root's class name offset in the new class-name section
            if source.header.len() < 0x40 {
                return Err(Error::invalid_operation("The packfile header to write is too short."));
            }
            bw.write_bytes(&source.header[..0x24]);
            bw.write_u32(names.offsets[&root_name]);
            bw.write_bytes(&source.header[0x28..]);
        }
        None => write_header(&mut bw),
    }

    let table = |write: &dyn Fn(&mut Writer)| {
        let mut bw = Writer::new(big_endian);
        write(&mut bw);
        bw.finish()
    };
    let mut local_fixups = local_fixups;
    local_fixups.sort_by_key(|&(_, dst)| dst);
    let global_fixups = match source {
        Some(source) if source.globals_in_member_order => order.sorted(global_fixups),
        _ => {
            let mut sorted = global_fixups;
            sorted.sort_by_key(|f| f[0]);
            sorted
        }
    };
    let data = data.finish()?;
    let data_tables = [
        table(&|bw| local_fixups.iter().for_each(|&(src, dst)| bw.write_u32s(&[src, dst])))?,
        table(&|bw| global_fixups.iter().for_each(|row| bw.write_u32s(row)))?,
        table(&|bw| virtual_fixups.iter().for_each(|&(src, name)| bw.write_u32s(&[src, sections.class_names, name])))?,
    ];

    let parts = sections.order.map(|tag| match (tag, source) {
        (CLASS_NAMES, _) => (names.bytes.as_slice(), [&[] as &[u8]; 3]),
        (DATA, _) => (data.as_slice(), data_tables.each_ref().map(Vec::as_slice)),
        (_, Some(PackfileSource { types: t, .. })) => {
            (t.data.as_slice(), [&t.local_fixups, &t.global_fixups, &t.virtual_fixups].map(|f| f.as_slice()))
        }
        (_, None) => (&[] as &[u8], [&[] as &[u8]; 3]),
    });

    let mut headers = Vec::new();
    for tag in sections.order {
        bw.write_fix_str(tag, 19, 0);
        bw.write_u8(0xFF);
        headers.push(bw.position());
        bw.write_u32s(&[0; 7]);
        match source {
            Some(source) => bw.write_bytes(&source.section_header_extra),
            None => bw.write_pattern(16, 0xFF),
        }
    }

    for ((tag, header), (contents, tables)) in sections.order.into_iter().zip(headers).zip(parts) {
        let start = bw.position();
        bw.write_bytes(contents);
        pad_ff(&mut bw);
        let mut ends = [bw.position() - start; 4];
        for (i, table) in tables.into_iter().enumerate() {
            // Padded to 16, and to the source's length where it was longer (Havok 5.5 leaves empty rows)
            let table_start = bw.position();
            bw.write_bytes(table);
            pad_ff(&mut bw);
            let length = source.filter(|_| tag == DATA).map_or(0, |s| s.data_table_lengths[i]);
            let written = (bw.position() - table_start) as usize;
            bw.write_pattern(length.saturating_sub(written), 0xFF);
            ends[i + 1] = bw.position() - start;
        }
        let [data, local, global, end] = ends;
        bw.step_in(header)?;
        for value in [start, data, local, global, end, end, end] {
            bw.write_u32(value as u32);
        }
        bw.step_out()?;
    }
    if u32::try_from(bw.length()).is_err() {
        return Err(Error::invalid_operation("The packfile is larger than the 4 GB its offsets can express."));
    }
    bw.finish()
}

/// The header of DS3's hk_2014 files, extended header included.
fn write_header(bw: &mut Writer) {
    bw.write_u32s(&[MAGIC_0, MAGIC_1]);
    bw.write_i32(0); // user tag
    bw.write_i32(0x0B); // version
    bw.write_bytes(&[8, 1, 0, 1]); // pointer size, little-endian, padding option, base class
    bw.write_i32(3); // sections
    bw.write_i32(2); // contents section
    bw.write_i32(0); // contents offset
    bw.write_i32(0); // contents class name section
    bw.write_i32(0x4B); // contents class name offset: the root's name, after the four built-in class names
    bw.write_fix_str("hk_2014.1.0-r1", 16, 0xFF);
    bw.write_i32(0); // flags
    bw.write_i16(21);
    bw.write_i16(16); // size of the extended header
    bw.write_i32s(&[20, 0, 0, 0]);
}

fn pad_ff(bw: &mut Writer) {
    let padding = -bw.position() & 15;
    bw.write_pattern(padding as usize, 0xFF);
}

/// The name of the class an object is written as.
fn class_name(registry: &'static TypeRegistry, record: &Record) -> String {
    crate::reflection::class_name(registry.object_type(record.ty()))
}

/// The class-name section, and where the names are in it.
struct ClassNames {
    bytes: Vec<u8>,
    big_endian: bool,
    offsets: HashMap<String, u32>,
}

impl ClassNames {
    fn new(source: Option<&PackfileSource>, big_endian: bool) -> Self {
        let mut names = Self { bytes: Vec::new(), big_endian, offsets: HashMap::new() };
        match source {
            // The source's section as it was, so names keep their offsets; classes it lacks are appended
            Some(source) if !source.class_names.is_empty() => {
                names.bytes.clone_from(&source.class_names);
                let mut position = 0;
                while position + 5 < names.bytes.len() {
                    position += 5;
                    let name = names.bytes[position..].split(|&b| b == 0).next().unwrap_or_default();
                    let name = sb_io::encoding::decode_ascii(name);
                    let length = name.len();
                    names.offsets.insert(name, position as u32);
                    position += length + 1;
                }
            }
            // The names Havok always has
            _ => {
                names.add("hkClass", 0x33D42383);
                names.add("hkClassMember", 0xB0EFA719);
                names.add("hkClassEnum", 0x8A3609CF);
                names.add("hkClassEnumItem", 0xCE6F8A6C);
            }
        }
        names
    }

    fn add(&mut self, name: &str, signature: u32) -> u32 {
        let signature = if self.big_endian { signature.to_be_bytes() } else { signature.to_le_bytes() };
        self.bytes.extend_from_slice(&signature);
        self.bytes.push(0x09);
        let offset = self.bytes.len() as u32;
        self.bytes.extend_from_slice(name.as_bytes());
        self.bytes.push(0);
        self.offsets.insert(name.to_owned(), offset);
        offset
    }
}

/// The order pointers were written in as members: a node per object, with each array's contents as a child at the
/// array member, since those are written later.
struct MemberOrder {
    nodes: Vec<Vec<OrderItem>>,
    current: usize,
}

#[derive(Clone, Copy)]
enum OrderItem {
    Pointer(u32),
    Node(usize),
}

impl MemberOrder {
    const ROOT: usize = 0;

    fn add_node(&mut self, parent: usize) -> usize {
        self.nodes.push(Vec::new());
        let node = self.nodes.len() - 1;
        self.nodes[parent].push(OrderItem::Node(node));
        node
    }

    fn add_pointer(&mut self, position: u32) {
        self.nodes[self.current].push(OrderItem::Pointer(position));
    }

    fn sorted(&self, mut fixups: Vec<[u32; 3]>) -> Vec<[u32; 3]> {
        let mut ranks = HashMap::new();
        let mut stack = vec![OrderItem::Node(Self::ROOT)];
        while let Some(item) = stack.pop() {
            match item {
                OrderItem::Pointer(position) => {
                    let rank = ranks.len();
                    ranks.entry(position).or_insert(rank);
                }
                OrderItem::Node(node) => stack.extend(self.nodes[node].iter().rev()),
            }
        }
        fixups.sort_by_key(|&[src, ..]| (ranks.get(&src).copied().unwrap_or(usize::MAX), src));
        fixups
    }
}

/// The order the sections are written in, and the indices of those that are referred to.
struct SectionOrder {
    order: [&'static str; 3],
    class_names: u32,
    types: u32,
    data: u32,
}

impl SectionOrder {
    fn new(source: Option<&PackfileSource>) -> Self {
        let find = |tag: &String| SECTION_ORDER.into_iter().find(|t| t == tag);
        let order = (source.map(|s| s.section_order.iter().filter_map(find).collect::<Vec<_>>()))
            .filter(|order| {
                source.is_some_and(|s| s.section_order.len() == 3) && SECTION_ORDER.iter().all(|t| order.contains(t))
            })
            .and_then(|order| <[&str; 3]>::try_from(order).ok())
            .unwrap_or(SECTION_ORDER);
        let index = |tag| (0..).zip(order).find(|(_, t)| *t == tag).map_or(0, |(i, _)| i);
        Self { order, class_names: index(CLASS_NAMES), types: index(TYPES), data: index(DATA) }
    }
}

/// Something an object owns that is written after it.
#[derive(Clone, Copy)]
enum Local<'a> {
    String { fixup: usize, text: &'a str },
    Array { fixup: usize, element: Type<'static>, items: &'a Items, node: usize },
    Pad,
}

/// The queues reproduce HKX2's order of objects and local data exactly; both are nested by depth.
struct State<'a> {
    objects: &'a ObjectGraph,
    registry: &'static TypeRegistry,
    source: Option<&'a PackfileSource>,
    preserve: bool,
    pointer_size: usize,
    data: Writer,
    names: ClassNames,
    sections: SectionOrder,

    object_queues: Vec<VecDeque<ObjectId>>,
    object_queue: usize,
    written: HashMap<ObjectId, u32>,
    /// The pointers to each object that is queued but not written.
    pending: HashMap<ObjectId, Vec<u32>>,

    local_queues: Vec<VecDeque<Local<'a>>>,
    local_queue: usize,

    /// Each pointer, and what it points to.
    local_fixups: Vec<(u32, u32)>,
    global_fixups: Vec<[u32; 3]>,
    virtual_fixups: Vec<(u32, u32)>,
    order: MemberOrder,
}

impl<'a> State<'a> {
    fn new(objects: &'a ObjectGraph, source: Option<&'a PackfileSource>, preserve: bool) -> Self {
        let big_endian = source.is_some_and(|s| s.big_endian);
        Self {
            objects,
            registry: objects.registry(),
            source,
            preserve,
            pointer_size: source.map_or(8, |s| s.pointer_size.into()),
            data: Writer::new(big_endian),
            names: ClassNames::new(source, big_endian),
            sections: SectionOrder::new(source),
            object_queues: vec![VecDeque::new()],
            object_queue: 0,
            written: HashMap::new(),
            pending: HashMap::new(),
            local_queues: vec![VecDeque::new()],
            local_queue: 0,
            local_fixups: Vec::new(),
            global_fixups: Vec::new(),
            virtual_fixups: Vec::new(),
            order: MemberOrder { nodes: vec![Vec::new()], current: MemberOrder::ROOT },
        }
    }

    fn get(&self, id: ObjectId) -> Result<&'a Record> {
        self.objects.get(id).ok_or_else(|| {
            Error::invalid_operation(format!("There is no object {}, but something points to it.", id.0))
        })
    }

    fn position(&self) -> u32 {
        self.data.position() as u32
    }

    fn write_objects(&mut self, root: ObjectId) -> Result<()> {
        let mut seen = HashSet::new();
        self.object_queues[0].push_back(root);
        while let Some(id) = next_in(&mut self.object_queues, |_| Ok(()))? {
            self.object_queue = self.object_queues.len() - 1;
            if !seen.insert(id) {
                continue;
            }

            let record = self.get(id)?;
            let ty = self.registry.object_type(record.ty());
            let name = class_name(self.registry, record);
            let name_offset = match self.names.offsets.get(&name) {
                Some(&offset) => offset,
                None => {
                    let signature =
                        ty.hash.ok_or_else(|| Error::invalid_operation(format!("{ty} has no signature.")))?;
                    self.names.add(&name, signature)
                }
            };

            let start = self.position();
            self.virtual_fixups.push((start, name_offset));
            for pointer in self.pending.remove(&id).unwrap_or_default() {
                self.global_fixups.push([pointer, self.sections.data, start]);
            }
            self.written.insert(id, start);

            self.order.current = self.order.add_node(MemberOrder::ROOT);
            self.record(ty, record)?;
            self.rel_array_data(ty, record, start)?;
            self.data.pad(16)?;

            // Array contents and strings, deepest queue first, padding as each queue empties
            loop {
                let data = &mut self.data;
                let Some(local) = next_in(&mut self.local_queues, |_| data.pad(16))? else { break };
                self.local_queue = self.local_queues.len() - 1;
                self.local(local)?;
            }
            self.data.pad(16)?;
        }
        Ok(())
    }

    fn local(&mut self, local: Local<'a>) -> Result<()> {
        let position = self.position();
        match local {
            Local::Pad => self.data.pad(16)?,
            Local::String { fixup, text } => {
                self.local_fixups[fixup].1 = position;
                self.data.write_bytes(&text::encode(text));
                self.data.write_u8(0);
                self.data.pad(16)?;
            }
            Local::Array { fixup, element, items, node } => {
                self.local_fixups[fixup].1 = position;
                let outer = std::mem::replace(&mut self.order.current, node);
                // Anything the elements queue comes first
                self.local_queue += 1;
                // A queue that stays empty still pads when it is dropped
                if self.local_queue == self.local_queues.len() {
                    self.local_queues.push(VecDeque::new());
                }
                self.items(element, items)?;
                self.local_queue -= 1;
                self.order.current = outer;
            }
        }
        Ok(())
    }

    /// Adds a fixup whose target is filled in once that is written.
    fn add_local_fixup(&mut self, pointer: u32) -> usize {
        self.local_fixups.push((pointer, 0));
        self.local_fixups.len() - 1
    }

    fn queue_local(&mut self, local: Local<'a>) {
        // Queues can collapse below the depth the last action ran at
        while self.local_queues.len() <= self.local_queue {
            self.local_queues.push(VecDeque::new());
        }
        self.local_queues[self.local_queue].push_back(local);
    }

    /// Writes a record at the current position: its fields at their offsets, zeroes between, to its size.
    fn record(&mut self, ty: Type<'static>, record: &'a Record) -> Result<()> {
        if self.registry.object_type(record.ty()) != self.registry.object_type(ty)
            || record.values().len() != ty.fields().len()
        {
            return Err(Error::invalid_operation(format!("A {} is where a {ty} should be.", record.ty())));
        }

        let start = self.data.position();
        for (field, value) in ty.fields().iter().zip(record.values()) {
            let field_type = ty.field_type(field);
            let left = i64::from(field.offset) - (self.data.position() - start);
            if left < 0 {
                return Err(Error::invalid_operation(format!(
                    "Wrote past the start of \"{}\" in \"{ty}\". Its registry describes {}-bit files; the file being \
                     written is {}-bit.",
                    field.name,
                    if self.registry.is_32_bit() { 32 } else { 64 },
                    self.pointer_size * 8
                )));
            }
            self.data.write_pattern(left as usize, 0);

            if !field.is_serialized() {
                self.unserialized(field_type, value)?;
            } else if &*field.name == "class" && *value == Value::Pointer(None) && &*ty.name == "hkVariant" {
                self.variant_class(record)?;
            } else {
                self.value(field_type, value)?;
            }
        }
        let left = i64::from(ty.size) - (self.data.position() - start);
        self.data.write_pattern(left.max(0) as usize, 0);
        Ok(())
    }

    /// The bytes read, else zeroes, but an unserialized hkArray as Havok's own packfiles hold them: no data,
    /// DONT_DEALLOCATE.
    fn unserialized(&mut self, ty: Type, value: &Value) -> Result<()> {
        let size = ty.byte_size();
        match value {
            Value::Unserialized(bytes) if self.preserve && !bytes.is_empty() => {
                if bytes.len() != size {
                    return Err(Error::invalid_operation(format!("A {ty} can't have {} bytes.", bytes.len())));
                }
                self.data.write_bytes(bytes);
            }
            _ if self.preserve && &*ty.name == "hkArray" => {
                self.null_pointer();
                self.data.write_u32s(&[0, 0x80000000]);
                self.data.write_pattern(size.saturating_sub(self.pointer_size + 8), 0);
            }
            _ => self.data.write_pattern(size, 0),
        }
        Ok(())
    }

    /// An hkVariant's class points at the object's hkClass in the `__types__` section kept from the source.
    fn variant_class(&mut self, variant: &Record) -> Result<()> {
        if let (Some(source), Some(Value::Pointer(Some(object)))) = (self.source, variant.get("object")) {
            let name = class_name(self.registry, self.get(*object)?);
            if let Some(&class) = source.types.classes.get(&name) {
                let position = self.position();
                self.global_fixups.push([position, self.sections.types, class]);
                self.order.add_pointer(position);
            }
        }
        self.null_pointer();
        Ok(())
    }

    fn null_pointer(&mut self) {
        self.data.write_pattern(self.pointer_size, 0);
    }

    fn value(&mut self, ty: Type<'static>, value: &'a Value) -> Result<()> {
        match (ty.kind(), value) {
            (TypeKind::Bool, Value::Bool(v)) => self.data.write_bool(*v),
            (TypeKind::Int, Value::Int(v)) => self.int(ty, *v as u64),
            (TypeKind::Int, Value::UInt(v)) => self.int(ty, *v),
            (TypeKind::Float, Value::Float(v)) if !ty.is_double() => self.float(ty, *v),
            (TypeKind::Float, Value::Double(v)) if ty.is_double() => self.data.write_f64(*v),
            (TypeKind::String, Value::String(text)) => {
                let pointer = self.position();
                self.null_pointer();
                if let Some(text) = text {
                    let fixup = self.add_local_fixup(pointer);
                    self.queue_local(Local::String { fixup, text });
                }
            }
            (TypeKind::Pointer, Value::Pointer(target)) => self.object_pointer(ty, *target)?,
            (TypeKind::Record, Value::Record(record)) => self.record(ty, record)?,
            (TypeKind::Array, value) => self.array(ty, value)?,
            _ => return Err(wrong_value(ty, value)),
        }
        Ok(())
    }

    fn int(&mut self, ty: Type, bits: u64) {
        match ty.int_storage() {
            IntStorage::I8 | IntStorage::U8 => self.data.write_u8(bits as u8),
            IntStorage::I16 | IntStorage::U16 => self.data.write_u16(bits as u16),
            IntStorage::I32 | IntStorage::U32 => self.data.write_u32(bits as u32),
            IntStorage::I64 | IntStorage::U64 => self.data.write_u64(bits),
        }
    }

    fn float(&mut self, ty: Type, value: f32) {
        if ty.size == 2 {
            self.data.write_u16((value.to_bits() >> 16) as u16);
        } else {
            self.data.write_f32(value);
        }
    }

    fn object_pointer(&mut self, ty: Type, target: Option<ObjectId>) -> Result<()> {
        if let Some(target) = target {
            let class = self.get(target)?.ty();
            if !self.registry.can_point_to(ty, class) {
                return Err(Error::invalid_operation(format!("A {ty} can't point at a {class}.")));
            }
            let position = self.position();
            self.order.add_pointer(position);
            if let Some(&written) = self.written.get(&target) {
                self.global_fixups.push([position, self.sections.data, written]);
            } else if let Some(pointers) = self.pending.get_mut(&target) {
                pointers.push(position);
            } else {
                self.pending.insert(target, vec![position]);
                let queue = self.object_queue + 1;
                if queue == self.object_queues.len() {
                    self.object_queues.push(VecDeque::new());
                }
                self.object_queues[queue].push_back(target);
            }
        }
        self.null_pointer();
        Ok(())
    }

    fn vector(&mut self, v: Vector4) {
        self.data.write_vector4(v);
    }

    fn array(&mut self, ty: Type<'static>, value: &'a Value) -> Result<()> {
        let shape = ty.array_shape();
        match (shape, value) {
            (ArrayShape::Vector4, Value::Vector4(v)) => self.vector(*v),
            (ArrayShape::Quaternion, Value::Quaternion(Quaternion { x, y, z, w })) => {
                self.data.write_f32s(&[*x, *y, *z, *w])
            }
            (ArrayShape::Matrix3, Value::Matrix3(rows)) => rows.iter().for_each(|row| self.vector(*row)),
            (ArrayShape::Matrix4, Value::Matrix4(rows)) => rows.iter().for_each(|row| self.vector(*row)),
            (ArrayShape::Array | ArrayShape::SimpleArray, Value::Array(array)) => {
                let element = ty.element()?;
                let count = u32::try_from(array.items.len()).ok().filter(|&count| count < 0x4000_0000);
                let count = count
                    .ok_or_else(|| Error::invalid_operation(format!("An {ty} has too many elements to write.")))?;
                let pointer = self.position();
                self.null_pointer();
                self.data.write_u32(count);
                // hkArray: capacity and DONT_DEALLOCATE. hkSimpleArray is just the pointer and count.
                if shape == ArrayShape::Array {
                    let read = array.flags.filter(|flags| self.preserve && flags & 0x3FFFFFFF == count);
                    self.data.write_u32(read.unwrap_or(count | 0x80000000));
                }
                if count > 0 {
                    let node = self.order.add_node(self.order.current);
                    let fixup = self.add_local_fixup(pointer);
                    self.queue_local(Local::Array { fixup, element, items: &array.items, node });
                    // HKX2 pads after arrays of records and of matrices and quaternions, not after other arrays
                    if pads_after_array(element) {
                        self.queue_local(Local::Pad);
                    }
                }
            }
            // The count and offset are filled in when the data is written after the object
            (ArrayShape::RelArray, Value::Array(_)) => self.data.write_u32(0),
            (ArrayShape::Fixed(count), Value::Array(array)) => {
                if array.items.len() != count {
                    return Err(Error::invalid_operation(format!("A {ty} can't have {} elements.", array.items.len())));
                }
                self.items(ty.element()?, &array.items)?;
            }
            (ArrayShape::RelArray32 | ArrayShape::Any | ArrayShape::PropertyBag | ArrayShape::Unsupported, _) => {
                return Err(Error::unsupported(format!("Writing arrays of type {} is not supported.", ty.name)))
            }
            _ => return Err(wrong_value(ty, value)),
        }
        Ok(())
    }

    fn items(&mut self, element: Type<'static>, items: &'a Items) -> Result<()> {
        if std::mem::discriminant(items) != std::mem::discriminant(&Items::empty(element)) {
            return Err(Error::invalid_operation(format!("An array of {element} holds elements of another type.")));
        }
        match items {
            Items::Bool(values) => self.data.write_bools(values),
            Items::I8(values) => self.data.write_i8s(values),
            Items::U8(values) => self.data.write_bytes(values),
            Items::I16(values) => self.data.write_i16s(values),
            Items::U16(values) => self.data.write_u16s(values),
            Items::I32(values) => self.data.write_i32s(values),
            Items::U32(values) => self.data.write_u32s(values),
            Items::I64(values) => self.data.write_i64s(values),
            Items::U64(values) => self.data.write_u64s(values),
            Items::F32(values) => values.iter().for_each(|v| self.float(element, *v)),
            Items::Vector4(values) => values.iter().for_each(|v| self.vector(*v)),
            Items::Records(records) => records.iter().try_for_each(|r| self.record(element, r))?,
            Items::Values(values) => values.iter().try_for_each(|v| self.value(element, v))?,
        }
        Ok(())
    }

    /// hkRelArray data follows the object it belongs to; each field holds its count and its offset from the field.
    fn rel_array_data(&mut self, ty: Type<'static>, record: &'a Record, start: u32) -> Result<()> {
        for (field, value) in ty.fields().iter().zip(record.values()) {
            let field_type = ty.field_type(field);
            let Value::Array(array) = value else { continue };
            if !field.is_serialized() || &*field_type.name != "hkRelArray" || array.items.is_empty() {
                continue;
            }

            let element = field_type.element()?;
            // Each array's data starts on 16 bytes, as the faces and indices of DS3's polytopes do
            self.data.pad(element.alignment.max(16).into())?;
            let data = self.data.position();
            self.items(element, &array.items)?;

            let position = i64::from(start) + i64::from(field.offset);
            let (count, offset) = (u16::try_from(array.items.len()), u16::try_from(data - position));
            let (Ok(count), Ok(offset)) = (count, offset) else {
                return Err(Error::invalid_operation(format!(
                    "\"{}\" of \"{ty}\" is too large: its count and offset are 16-bit.",
                    field.name
                )));
            };
            self.data.step_in(position)?;
            self.data.write_u16s(&[count, offset]);
            self.data.step_out()?;
        }
        Ok(())
    }
}

/// Takes from the deepest queue, dropping those that are empty (but the first).
fn next_in<T>(queues: &mut Vec<VecDeque<T>>, mut dropped: impl FnMut(usize) -> Result<()>) -> Result<Option<T>> {
    loop {
        let Some(queue) = queues.last_mut() else { return Ok(None) };
        if let Some(item) = queue.pop_front() {
            return Ok(Some(item));
        }
        if queues.len() == 1 {
            return Ok(None);
        }
        queues.pop();
        dropped(queues.len())?;
    }
}

fn pads_after_array(element: Type) -> bool {
    match element.kind() {
        TypeKind::Record => true,
        TypeKind::Array => {
            matches!(element.array_shape(), ArrayShape::Quaternion | ArrayShape::Matrix3 | ArrayShape::Matrix4)
        }
        _ => false,
    }
}

fn wrong_value(ty: Type, value: &Value) -> Error {
    Error::invalid_operation(format!("A {ty} can't be written from {}.", value.describe()))
}
