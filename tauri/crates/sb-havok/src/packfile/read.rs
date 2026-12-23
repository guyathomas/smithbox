use super::{text, Packfile, PackfileSource, TypesSection, CLASS_NAMES, MAGIC_0, MAGIC_1, TYPES};
use crate::limits::Limits;
use crate::reflection::{ArrayShape, IntStorage, Type, TypeKind, TypeRegistry};
use crate::value::{Array, Items, ObjectGraph, ObjectId, Record, Value};
use sb_io::encoding::decode_ascii;
use sb_io::{Error, Quaternion, Reader, Result, Vector4};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

/// Reads a packfile's objects, starting from its root.
pub fn read(data: &[u8], registry: &'static TypeRegistry) -> Result<Packfile> {
    let big_endian = data.get(0x11) == Some(&0);
    let mut br = Reader::new(big_endian, data);
    if br.read_u32()? != MAGIC_0 || br.read_u32()? != MAGIC_1 {
        return Err(Error::invalid_data("Not a packfile."));
    }
    br.read_i32()?; // user tag
    let version = br.read_i32()?;
    let pointer_size = br.read_u8()?;
    if !matches!(pointer_size, 4 | 8) {
        return Err(Error::invalid_data(format!("A packfile can't have {pointer_size}-byte pointers.")));
    }
    br.skip(3); // byte order, padding option, base class
    let section_count = br.read_i32()?;
    let contents_section = br.read_u32()?;
    let contents_offset = br.read_u32()?;

    // From version 11 the section headers start after an extended header, and are 16 bytes longer
    let (sections_start, extra_size) =
        if version >= 0x0B { (0x40 + i64::from(br.get_i16(0x3E)?), 16) } else { (0x40, 0) };
    let header = usize::try_from(sections_start).ok().and_then(|end| data.get(..end)).filter(|h| h.len() >= 0x40);
    let header = header.ok_or_else(|| Error::invalid_data("The packfile's section headers are outside the file."))?;

    br.set_position(sections_start);
    let mut sections = Vec::new();
    let mut section_header_extra = Vec::new();
    for i in 0..section_count {
        let tag = br.read_fix_str(19)?;
        br.read_u8()?;
        let start = br.read_u32()?;
        let ends = [br.read_u32()?, br.read_u32()?, br.read_u32()?, br.read_u32()?];
        br.skip(8); // imports, end
        let extra = br.read_bytes(extra_size)?;
        if i == 0 {
            section_header_extra = extra.to_vec();
        }
        sections.push(Section::new(data, tag, start, ends, big_endian)?);
    }

    let names = (sections.iter().find(|s| s.tag == CLASS_NAMES))
        .ok_or_else(|| Error::invalid_data("The packfile has no class names."))?;
    let (class_names, class_names_end) = read_class_names(names.data)?;
    let contents = (sections.get(contents_section as usize))
        .ok_or_else(|| Error::invalid_data("The packfile's contents are in a section it doesn't have."))?;

    let mut state = State {
        registry,
        section: contents,
        section_index: contents_section,
        class_names: &class_names,
        big_endian,
        pointer_size: pointer_size.into(),
        ids: HashMap::new(),
        pending: VecDeque::new(),
        strings: HashMap::new(),
        limits: Limits::new(data.len()),
    };
    let root = state.object(contents_offset, None)?;
    let mut objects = Vec::new();
    while let Some((offset, ty)) = state.pending.pop_front() {
        // Objects are numbered in the order they are queued
        objects.push((offset, state.record(ty, offset.into())?));
    }
    let (objects, root) = in_file_order(registry, objects, root);

    Ok(Packfile {
        objects,
        root,
        source: PackfileSource {
            header: header.to_vec(),
            section_header_extra,
            types: read_types(&sections, &class_names, big_endian),
            pointer_size,
            big_endian,
            class_names: names.data[..class_names_end].to_vec(),
            data_table_lengths: [contents.local_raw, contents.global_raw, contents.virtual_raw].map(<[u8]>::len),
            section_order: sections.iter().map(|s| s.tag.clone()).collect(),
            globals_in_member_order: !contents.globals_are_sorted(big_endian),
        },
    })
}

/// Sorts the objects by their offset, and renumbers the pointers.
fn in_file_order(
    registry: &'static TypeRegistry,
    objects: Vec<(u32, Record)>,
    root: ObjectId,
) -> (ObjectGraph, ObjectId) {
    let mut order: Vec<usize> = (0..objects.len()).collect();
    order.sort_by_key(|&i| objects[i].0);
    let mut new_ids = vec![ObjectId(0); objects.len()];
    for (new, &old) in (0..).zip(&order) {
        new_ids[old] = ObjectId(new);
    }

    let mut sorted: Vec<(u32, Record)> = objects;
    sorted.sort_by_key(|(offset, _)| *offset);
    let mut records: Vec<Record> = sorted.into_iter().map(|(_, record)| record).collect();
    for record in &mut records {
        record.visit_pointers_mut(&mut |pointer| *pointer = pointer.map(|id| new_ids[id.0 as usize]));
    }
    (ObjectGraph::from_objects(registry, records), new_ids[root.0 as usize])
}

struct Section<'a> {
    tag: String,
    data: &'a [u8],
    local_raw: &'a [u8],
    global_raw: &'a [u8],
    virtual_raw: &'a [u8],
    /// Offsets of arrays and strings, by the offset of the pointer.
    local: HashMap<u32, u32>,
    /// Section and offset of objects, by the offset of the pointer.
    global: HashMap<u32, (u32, u32)>,
    /// Offsets of class names, by the offset of the object.
    classes: HashMap<u32, u32>,
}

/// The rows of a fixup table. Unused ones are filled with 0xFF.
fn rows<const N: usize>(table: &[u8], big_endian: bool) -> impl Iterator<Item = [u32; N]> + '_ {
    let value = move |bytes: &[u8]| {
        let bytes = [bytes[0], bytes[1], bytes[2], bytes[3]];
        if big_endian {
            u32::from_be_bytes(bytes)
        } else {
            u32::from_le_bytes(bytes)
        }
    };
    let rows = table.chunks_exact(N * 4).map(move |row| std::array::from_fn(|i| value(&row[i * 4..])));
    rows.filter(|row: &[u32; N]| row[0] != u32::MAX)
}

impl<'a> Section<'a> {
    /// The ends are those of the data, the local, the global and the virtual fixups, from the start.
    fn new(file: &'a [u8], tag: String, start: u32, ends: [u32; 4], big_endian: bool) -> Result<Self> {
        let part = |from: u32, to: u32| {
            let (from, to) = (start as usize + from as usize, start as usize + to as usize);
            file.get(from..to)
                .ok_or_else(|| Error::invalid_data(format!("The packfile section {tag} is outside the file.")))
        };
        let (data, local_raw) = (part(0, ends[0])?, part(ends[0], ends[1])?);
        let (global_raw, virtual_raw) = (part(ends[1], ends[2])?, part(ends[2], ends[3])?);
        Ok(Self {
            data,
            local_raw,
            global_raw,
            virtual_raw,
            local: rows(local_raw, big_endian).map(|[src, dst]| (src, dst)).collect(),
            global: rows(global_raw, big_endian).map(|[src, section, dst]| (src, (section, dst))).collect(),
            classes: rows(virtual_raw, big_endian).map(|[src, _, name]| (src, name)).collect(),
            tag,
        })
    }

    /// Whether the global fixups are in source-offset order. Havok 5.5 writes them in member order instead, where an
    /// array's element pointers come at the array member, before any pointer member declared after it
    /// (hkaRagdollInstance: rigidBodies' elements, then skeleton at +44).
    fn globals_are_sorted(&self, big_endian: bool) -> bool {
        rows(self.global_raw, big_endian).map(|[src, _, _]| src).is_sorted()
    }

    fn c_string(&self, offset: u32) -> Result<String> {
        let bytes = self.data.get(offset as usize..).ok_or_else(|| self.outside(offset.into()))?;
        Ok(text::decode(bytes.split(|&b| b == 0).next().unwrap_or_default()))
    }

    fn outside(&self, offset: u64) -> Error {
        Error::invalid_data(format!("0x{offset:X} is outside the packfile section {}.", self.tag))
    }
}

/// The class names by their offset (each is a signature, 0x09, then the name), and where they end.
fn read_class_names(data: &[u8]) -> Result<(HashMap<u32, String>, usize)> {
    let mut names = HashMap::new();
    let mut position = 0;
    while position + 5 < data.len() && data[position..position + 4] != [0xFF; 4] {
        position += 5;
        let name = &data[position..];
        let length = name.iter().position(|&b| b == 0);
        let length = length.ok_or_else(|| Error::invalid_data("The packfile's class names have no end."))?;
        names.insert(position as u32, decode_ascii(&name[..length]));
        position += length + 1;
    }
    Ok((names, position))
}

fn read_types(sections: &[Section], class_names: &HashMap<u32, String>, big_endian: bool) -> TypesSection {
    let Some(types) = sections.iter().find(|s| s.tag == TYPES) else { return TypesSection::default() };
    let mut classes = HashMap::new();
    for [offset, _, name] in rows(types.virtual_raw, big_endian) {
        // The last fixup of an offset is the one that counts
        let name = types.classes.get(&offset).unwrap_or(&name);
        if class_names.get(name).is_none_or(|name| name != "hkClass") {
            continue;
        }
        // An hkClass starts with a pointer to its name
        if let Some(name) = types.local.get(&offset).and_then(|&name| types.c_string(name).ok()) {
            classes.entry(name).or_insert(offset);
        }
    }
    TypesSection {
        data: types.data.to_vec(),
        local_fixups: types.local_raw.to_vec(),
        global_fixups: types.global_raw.to_vec(),
        virtual_fixups: types.virtual_raw.to_vec(),
        classes,
    }
}

struct State<'a> {
    registry: &'static TypeRegistry,
    section: &'a Section<'a>,
    section_index: u32,
    class_names: &'a HashMap<u32, String>,
    big_endian: bool,
    pointer_size: u64,
    ids: HashMap<u32, ObjectId>,
    /// Objects that have an id but haven't been read.
    pending: VecDeque<(u32, Type<'static>)>,
    /// By offset, for files whose strings share one.
    strings: HashMap<u32, Arc<str>>,
    limits: Limits,
}

impl State<'_> {
    /// The id of the object at an offset, whose class comes from the virtual fixup there. The object is read later, so
    /// that long chains of objects don't nest. Fails if the pointer's type doesn't allow the class.
    fn object(&mut self, offset: u32, pointer: Option<Type<'static>>) -> Result<ObjectId> {
        let name = (self.section.classes.get(&offset).and_then(|name| self.class_names.get(name)))
            .ok_or_else(|| Error::invalid_data(format!("No class for the object at 0x{offset:X}.")))?;
        let ty = self.registry.get_class(name).ok_or_else(|| {
            Error::invalid_data(format!("The class {name} is not in the {} registry.", self.registry.sdk_version()))
        })?;
        if let Some(pointer) = pointer.filter(|pointer| !self.registry.can_point_to(*pointer, ty)) {
            return Err(Error::invalid_data(format!("A {pointer} points at the {ty} at 0x{offset:X}.")));
        }
        if let Some(&id) = self.ids.get(&offset) {
            return Ok(id);
        }
        let id = ObjectId(self.ids.len() as u32);
        self.ids.insert(offset, id);
        self.pending.push_back((offset, ty));
        Ok(id)
    }

    fn bytes<const N: usize>(&self, offset: u64) -> Result<[u8; N]> {
        let bytes = usize::try_from(offset).ok().and_then(|start| self.section.data.get(start..)?.first_chunk());
        bytes.copied().ok_or_else(|| self.section.outside(offset))
    }

    fn u16(&self, offset: u64) -> Result<u16> {
        let bytes = self.bytes(offset)?;
        Ok(if self.big_endian { u16::from_be_bytes(bytes) } else { u16::from_le_bytes(bytes) })
    }

    fn u32(&self, offset: u64) -> Result<u32> {
        let bytes = self.bytes(offset)?;
        Ok(if self.big_endian { u32::from_be_bytes(bytes) } else { u32::from_le_bytes(bytes) })
    }

    fn u64(&self, offset: u64) -> Result<u64> {
        let bytes = self.bytes(offset)?;
        Ok(if self.big_endian { u64::from_be_bytes(bytes) } else { u64::from_le_bytes(bytes) })
    }

    fn f32(&self, offset: u64) -> Result<f32> {
        Ok(f32::from_bits(self.u32(offset)?))
    }

    fn vector(&self, offset: u64) -> Result<Vector4> {
        Ok(Vector4::new(self.f32(offset)?, self.f32(offset + 4)?, self.f32(offset + 8)?, self.f32(offset + 12)?))
    }

    fn record(&mut self, ty: Type<'static>, offset: u64) -> Result<Record> {
        self.limits.enter()?;
        let mut values = Vec::with_capacity(ty.fields().len());
        for field in ty.fields() {
            let (field_type, offset) = (ty.field_type(field), offset + field.offset.max(0) as u64);
            values.push(if field.is_serialized() {
                self.value(field_type, offset)?
            } else {
                self.unserialized(field_type, offset)?
            });
        }
        self.limits.leave();
        Ok(Record::from_values(ty, values))
    }

    /// Kept as bytes, when not all zero, so a rewrite gives them back.
    fn unserialized(&self, ty: Type, offset: u64) -> Result<Value> {
        let start = offset as usize;
        let bytes = self.section.data.get(start..start + ty.byte_size()).ok_or_else(|| self.section.outside(offset))?;
        Ok(Value::Unserialized(if bytes.iter().any(|&b| b != 0) { bytes.into() } else { Box::default() }))
    }

    fn value(&mut self, ty: Type<'static>, p: u64) -> Result<Value> {
        Ok(match ty.kind() {
            TypeKind::Bool => Value::Bool(self.bytes::<1>(p)? != [0]),
            TypeKind::Int => match ty.int_storage() {
                IntStorage::I8 => Value::Int(i8::from_le_bytes(self.bytes(p)?).into()),
                IntStorage::U8 => Value::UInt(self.bytes::<1>(p)?[0].into()),
                IntStorage::I16 => Value::Int((self.u16(p)? as i16).into()),
                IntStorage::U16 => Value::UInt(self.u16(p)?.into()),
                IntStorage::I32 => Value::Int((self.u32(p)? as i32).into()),
                IntStorage::U32 => Value::UInt(self.u32(p)?.into()),
                IntStorage::I64 => Value::Int(self.u64(p)? as i64),
                IntStorage::U64 => Value::UInt(self.u64(p)?),
            },
            // An hkHalf16 is the top 16 bits of a float
            TypeKind::Float if ty.size == 2 => Value::Float(f32::from_bits(u32::from(self.u16(p)?) << 16)),
            TypeKind::Float if ty.is_double() => Value::Double(f64::from_bits(self.u64(p)?)),
            TypeKind::Float => Value::Float(self.f32(p)?),
            TypeKind::String => Value::String(match self.fixup(p) {
                Some(string) => Some(self.string(string)?),
                None => None,
            }),
            TypeKind::Pointer => {
                Value::Pointer(match u32::try_from(p).ok().and_then(|p| self.section.global.get(&p)) {
                    // Pointers into another section aren't to objects: an hkVariant's class, in __types__
                    Some(&(section, target)) if section == self.section_index => Some(self.object(target, Some(ty))?),
                    _ => None,
                })
            }
            TypeKind::Record => Value::Record(Box::new(self.record(ty, p)?)),
            TypeKind::Array => self.array(ty, p)?,
            kind => return Err(Error::unsupported(format!("Reading {kind:?} ({ty}) is not supported."))),
        })
    }

    fn string(&mut self, offset: u32) -> Result<Arc<str>> {
        if let Some(string) = self.strings.get(&offset) {
            return Ok(string.clone());
        }
        let string: Arc<str> = self.section.c_string(offset)?.into();
        self.limits.add(string.len() as u64)?;
        self.strings.insert(offset, string.clone());
        Ok(string)
    }

    fn fixup(&self, p: u64) -> Option<u32> {
        u32::try_from(p).ok().and_then(|p| self.section.local.get(&p)).copied()
    }

    fn array(&mut self, ty: Type<'static>, p: u64) -> Result<Value> {
        let shape = ty.array_shape();
        let mut flags = None;
        let (count, data) = match shape {
            ArrayShape::Vector4 => return Ok(Value::Vector4(self.vector(p)?)),
            ArrayShape::Quaternion => {
                let v = self.vector(p)?;
                return Ok(Value::Quaternion(Quaternion::new(v.x, v.y, v.z, v.w)));
            }
            ArrayShape::Matrix3 => {
                return Ok([self.vector(p)?, self.vector(p + 16)?, self.vector(p + 32)?].into());
            }
            ArrayShape::Matrix4 => {
                let rows = [self.vector(p)?, self.vector(p + 16)?, self.vector(p + 32)?, self.vector(p + 48)?];
                return Ok(rows.into());
            }
            ArrayShape::Array | ArrayShape::SimpleArray => {
                let count = self.u32(p + self.pointer_size)?;
                if shape == ArrayShape::Array {
                    flags = Some(self.u32(p + self.pointer_size + 4)?);
                }
                // A negative count is an empty array, as is one without data
                match self.fixup(p) {
                    Some(data) if count as i32 > 0 => (count.into(), data.into()),
                    _ => (0, 0),
                }
            }
            // A 16-bit count and a 16-bit offset from the field to the data, which follows the object
            ArrayShape::RelArray => (self.u16(p)?.into(), p + u64::from(self.u16(p + 2)?)),
            ArrayShape::Fixed(count) => (count as u64, p),
            _ => return Err(Error::unsupported(format!("Reading arrays of type {} is not supported.", ty.name))),
        };
        let items = self.items(ty.element()?, count, data)?;
        Ok(Value::Array(Box::new(Array { items, flags })))
    }

    fn items(&mut self, element: Type<'static>, count: u64, data: u64) -> Result<Items> {
        let mut items = Items::empty(element);
        if count == 0 {
            return Ok(items);
        }
        let stride = element_size(element, self.pointer_size);
        let left = (self.section.data.len() as u64).saturating_sub(data);
        // Elements without a size can't be told from nothing, but still take memory here
        if count.checked_mul(stride.max(1)).is_none_or(|size| size > left) {
            return Err(Error::invalid_data(format!(
                "{count} elements of {element} at 0x{data:X} don't fit the file."
            )));
        }
        self.limits.add(count * stride.max(1))?;

        let offsets = (0..count).map(|i| data + i * stride);
        macro_rules! fill {
            ($values:ident, |$p:ident| $read:expr) => {{
                $values.reserve_exact(count as usize);
                for $p in offsets {
                    $values.push($read);
                }
            }};
        }
        match &mut items {
            Items::Bool(values) => fill!(values, |p| self.bytes::<1>(p)? != [0]),
            Items::I8(values) => fill!(values, |p| i8::from_le_bytes(self.bytes(p)?)),
            Items::U8(values) => {
                let start = data as usize;
                values.extend_from_slice(&self.section.data[start..start + count as usize]);
            }
            Items::I16(values) => fill!(values, |p| self.u16(p)? as i16),
            Items::U16(values) => fill!(values, |p| self.u16(p)?),
            Items::I32(values) => fill!(values, |p| self.u32(p)? as i32),
            Items::U32(values) => fill!(values, |p| self.u32(p)?),
            Items::I64(values) => fill!(values, |p| self.u64(p)? as i64),
            Items::U64(values) => fill!(values, |p| self.u64(p)?),
            Items::F32(values) if element.size == 2 => {
                fill!(values, |p| f32::from_bits(u32::from(self.u16(p)?) << 16))
            }
            Items::F32(values) => fill!(values, |p| self.f32(p)?),
            Items::Vector4(values) => fill!(values, |p| self.vector(p)?),
            Items::Records(values) => fill!(values, |p| self.record(element, p)?),
            Items::Values(values) => fill!(values, |p| self.value(element, p)?),
        }
        Ok(items)
    }
}

/// The distance between array elements.
fn element_size(element: Type, pointer_size: u64) -> u64 {
    match element.kind() {
        TypeKind::Pointer | TypeKind::String => pointer_size,
        _ => element.byte_size() as u64,
    }
}
