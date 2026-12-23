use super::io::Cursor;
use super::types::{read_declared, read_hashes};
use super::{HavokCompendium, Tagfile, TagfileDialect, TagfileSource, TypeSection};
use crate::limits::Limits;
use crate::reflection::builder::{build, identities};
use crate::reflection::{ArrayShape, IntStorage, Type, TypeKind, TypeRegistry, TypeTable};
use crate::value::{Array, Items, ObjectGraph, ObjectId, Record, Value};
use sb_io::encoding::decode_ascii;
use sb_io::{Error, Quaternion, Result, Vector4};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

/// Reads a tagfile. The compendium is needed for files that refer to one.
pub fn read(
    data: &[u8],
    registry: &'static TypeRegistry,
    dialect: &TagfileDialect,
    compendium: Option<&HavokCompendium>,
) -> Result<Tagfile> {
    let mut cursor = Cursor::new(data);
    let file = cursor.enter("TAG0")?;

    let version = cursor.enter("SDKV")?;
    let found = decode_ascii(cursor.slice(8)?);
    if found != dialect.sdk_version {
        return Err(Error::invalid_data(format!(
            "The tagfile is of SDK version {found}, but was expected to be of {}.",
            dialect.sdk_version
        )));
    }
    cursor.exit(&version)?;

    // Read later, through the items
    let contents = cursor.enter("DATA")?;
    let data_start = cursor.position;
    cursor.position = contents.end;

    let section;
    let (types, source) = match &*cursor.section_id()? {
        "TYPE" => {
            section = read_types(&mut cursor, registry)?.0;
            (section.types.clone(), TagfileSource::Types(section))
        }
        "TCRF" => {
            let section = cursor.enter("TCRF")?;
            let id = cursor.u64()?;
            cursor.zeros(16)?;
            cursor.exit(&section)?;
            let compendium = compendium.ok_or_else(|| {
                Error::invalid_operation(format!("The tagfile's types are in the compendium {id}, which wasn't given."))
            })?;
            if !compendium.ids.contains(&id) {
                return Err(Error::invalid_operation(format!(
                    "The tagfile's types are in the compendium {id}, but another one was given."
                )));
            }
            (compendium.types.clone(), TagfileSource::Compendium(id))
        }
        _ => return Err(Error::invalid_data("The tagfile has neither types nor a compendium reference.")),
    };

    let (objects, root) = read_index(&mut cursor, registry, &types, data_start)?;
    cursor.exit(&file)?;
    Ok(Tagfile { objects, root, source })
}

/// Reads a type compendium.
pub fn read_compendium(
    data: &[u8],
    registry: &'static TypeRegistry,
    dialect: &TagfileDialect,
) -> Result<HavokCompendium> {
    let mut cursor = Cursor::new(data);
    let file = cursor.enter("TCM0")?;

    let section = cursor.enter("TCID")?;
    let mut ids = Vec::new();
    for _ in 0..section.end.saturating_sub(cursor.position) / 8 {
        ids.push(cursor.u64()?);
    }
    cursor.exit(&section)?;

    let (section, top_level_types) = read_types(&mut cursor, registry)?;
    cursor.exit(&file)?;
    Ok(HavokCompendium {
        ids,
        sdk: dialect.sdk,
        types: section.types,
        top_level_types,
        type_section_bytes: Some(section.bytes),
        member_extra_values: section.member_extra_values,
    })
}

/// The types a tagfile or compendium describes itself, from its own type bodies and hashes, without a registry. Index 0
/// is the null type. Types without a body in the file (2019 files store bodies for only some types) have only a name
/// and template parameters. Empty for a tagfile that refers to a compendium. For comparing a game's types with a
/// registry.
pub fn read_type_descriptions(data: &[u8]) -> Result<TypeTable> {
    let mut cursor = Cursor::new(data);
    let file = cursor.enter(&cursor.section_id()?)?;
    while cursor.position < file.end {
        let id = cursor.section_id()?;
        let section = cursor.enter(&id)?;
        if id == "TYPE" {
            let mut types = read_declared(&mut cursor, &mut Limits::new(data.len()))?.types;
            for (index, hash) in read_hashes(&mut cursor, types.len())? {
                types[index].hash = Some(hash);
            }
            return build(types);
        }
        cursor.position = section.end;
    }
    build(Vec::new())
}

/// Reads a TYPE section and the types whose hashes it stores. The types are the registry's, found by identity; the
/// file's own are only read to work out the identities.
fn read_types(cursor: &mut Cursor, registry: &'static TypeRegistry) -> Result<(TypeSection, Vec<Type<'static>>)> {
    let start = cursor.position;
    let section = cursor.enter("TYPE")?;
    let declared = read_declared(cursor, &mut Limits::new(cursor.data.len()))?;

    let mut types = vec![None];
    for identity in &identities(&declared.types)?[1..] {
        let ty = registry.get(identity).ok_or_else(|| {
            Error::invalid_data(format!("The type {identity} is not in the {} registry.", registry.sdk_version()))
        })?;
        types.push(Some(ty));
    }

    let mut hashed_types = Vec::new();
    for (index, hash) in read_hashes(cursor, types.len())? {
        let ty = types[index].ok_or_else(|| Error::invalid_data("The tagfile has a hash for the null type."))?;
        if ty.hash != Some(hash) {
            return Err(Error::invalid_data(format!("The hash of the type {ty} isn't the registry's.")));
        }
        hashed_types.push(ty);
    }

    let padding = cursor.enter("TPAD")?;
    cursor.exit(&padding)?;
    cursor.exit(&section)?;
    let bytes = cursor.data[start..cursor.position].to_vec();
    Ok((TypeSection { bytes, types, member_extra_values: declared.member_extra_values }, hashed_types))
}

/// A run of objects of one type in DATA.
struct Item {
    ty: Option<Type<'static>>,
    offset: i64,
    count: u32,
}

fn read_index(
    cursor: &mut Cursor,
    registry: &'static TypeRegistry,
    types: &[Option<Type<'static>>],
    data_start: usize,
) -> Result<(ObjectGraph, ObjectId)> {
    /// The two kinds of item.
    const POINTER: u32 = 1;
    const ARRAY: u32 = 2;

    let index = cursor.enter("INDX")?;
    let section = cursor.enter("ITEM")?;
    let mut state = State {
        registry,
        data: cursor.data,
        items: Vec::new(),
        ids: HashMap::new(),
        pending: VecDeque::new(),
        strings: HashMap::new(),
        limits: Limits::new(cursor.data.len()),
    };
    let mut root = None;
    while cursor.position < section.end {
        let type_and_kind = cursor.u32()?;
        let offset = data_start as i64 + i64::from(cursor.u32()? as i32);
        let count = cursor.u32()?;
        let (type_index, kind) = (type_and_kind & 0xFFFFFF, type_and_kind >> 28);
        let ty = *types.get(type_index as usize).ok_or_else(|| {
            Error::invalid_data(format!("An item is of type {type_index}, but there are only {}.", types.len()))
        })?;
        if type_index != 0 && !matches!(kind, POINTER | ARRAY) {
            return Err(Error::invalid_data(format!("Items of kind {kind} are unknown.")));
        }

        let item = state.items.len();
        state.items.push(Item { ty, offset, count });
        if item > 0 && count > 0 && ty.is_some_and(|ty| ty.kind() == TypeKind::Record) {
            // The first object is the root, normally item 1
            if kind == POINTER || root.is_none() {
                let id = state.object(item)?;
                root.get_or_insert(id);
            }
        }
    }
    cursor.exit(&section)?;

    let mut objects = Vec::new();
    while let Some(item) = state.pending.pop_front() {
        // Objects are numbered in the order they are queued
        let Item { ty, offset, .. } = state.items[item];
        let ty = ty.ok_or_else(|| Error::invalid_data(format!("Item {item} has no type.")))?;
        objects.push(state.record(&mut state.cursor(offset)?, ty)?);
    }

    // PTCH is only used for loading files in place, and 2019 files leave it out when there are no pointers
    if cursor.position < index.end {
        let patches = cursor.enter("PTCH")?;
        cursor.position = patches.end;
    }
    cursor.exit(&index)?;
    let root = root.ok_or_else(|| Error::invalid_data("The tagfile has no objects."))?;
    Ok((ObjectGraph::from_objects(registry, objects), root))
}

struct State<'a> {
    registry: &'static TypeRegistry,
    data: &'a [u8],
    items: Vec<Item>,
    /// The object of each item that has been pointed at.
    ids: HashMap<usize, ObjectId>,
    /// Items that have an id but haven't been read.
    pending: VecDeque<usize>,
    /// The string of each item, so fields that refer to the same one share it.
    strings: HashMap<u64, Arc<str>>,
    limits: Limits,
}

impl<'a> State<'a> {
    fn cursor(&self, offset: i64) -> Result<Cursor<'a>> {
        let position = usize::try_from(offset).ok().filter(|position| *position <= self.data.len());
        let position =
            position.ok_or_else(|| Error::invalid_data(format!("Item data at {offset} is outside the file.")))?;
        Ok(Cursor { data: self.data, position })
    }

    fn item(&self, index: u64) -> Result<(usize, &Item)> {
        let item = usize::try_from(index).ok().and_then(|i| Some((i, self.items.get(i)?)));
        item.ok_or_else(|| {
            Error::invalid_data(format!("The tagfile refers to item {index}, but has only {}.", self.items.len()))
        })
    }

    /// The id of an item's first object. The object is read later, so that long chains of objects don't nest, and
    /// objects can refer back to the ones that own them.
    fn object(&mut self, item: usize) -> Result<ObjectId> {
        if let Some(&id) = self.ids.get(&item) {
            return Ok(id);
        }
        let id = ObjectId(self.ids.len() as u32);
        self.ids.insert(item, id);
        self.pending.push_back(item);
        Ok(id)
    }

    fn pointer(&mut self, pointer: Type<'static>, index: u64) -> Result<Value> {
        if index == 0 {
            return Ok(Value::Pointer(None));
        }
        let (item, &Item { ty, offset, count }) = self.item(index)?;
        match ty {
            Some(ty) if !self.registry.can_point_to(pointer, ty) => {
                Err(Error::invalid_data(format!("A {pointer} points at item {item}, which is a {ty}.")))
            }
            Some(ty) if count > 0 && ty.kind() != TypeKind::Record => {
                let items = self.items(&mut self.cursor(offset)?, ty, count.into())?;
                Ok(Value::PointedValues(Box::new(items)))
            }
            Some(_) if count > 0 => Ok(Value::Pointer(Some(self.object(item)?))),
            _ => Err(Error::invalid_data(format!("The tagfile points to item {item}, which is empty."))),
        }
    }

    fn string(&mut self, index: u64) -> Result<Option<Arc<str>>> {
        if index == 0 {
            return Ok(None);
        }
        if let Some(string) = self.strings.get(&index) {
            return Ok(Some(string.clone()));
        }
        let (_, &Item { ty, offset, count }) = self.item(index)?;
        if !ty.is_some_and(|ty| ty.kind() == TypeKind::Int && ty.int_storage() == IntStorage::U8) {
            return Err(Error::invalid_data(format!("Item {index} should be a string.")));
        }
        self.limits.add(count.into())?;
        // The last character is the terminator
        let bytes = self.cursor(offset)?.slice(count as usize)?;
        let characters = bytes.split_last().map_or(bytes, |(_, characters)| characters);
        let string: Arc<str> = characters.iter().map(|&b| char::from(b)).collect::<String>().into();
        self.strings.insert(index, string.clone());
        Ok(Some(string))
    }

    /// The contents of an array.
    fn array(&mut self, index: u64, element: Type<'static>) -> Result<Items> {
        if index == 0 {
            return Ok(Items::empty(element));
        }
        let (_, &Item { ty, offset, count }) = self.item(index)?;
        let ty = ty.ok_or_else(|| Error::invalid_data(format!("Item {index} has no type.")))?;
        let mut cursor = self.cursor(offset)?;
        let items = self.items(&mut cursor, ty, count.into())?;
        if ty == element {
            return Ok(items);
        }
        let error = |got| Error::invalid_data(format!("An array of {element} holds {got}."));
        items.coerce(element).map_err(error)
    }

    fn items(&mut self, cursor: &mut Cursor, element: Type<'static>, count: u64) -> Result<Items> {
        let mut items = Items::empty(element);
        if count == 0 {
            return Ok(items);
        }
        let size = count.checked_mul(element.byte_size().max(1) as u64);
        let left = cursor.data.len().saturating_sub(cursor.position);
        // Elements without a size can't be told from nothing, but still take memory here
        let size = size.filter(|size| *size <= left as u64).ok_or_else(|| {
            Error::invalid_data(format!("{count} elements of {element} at 0x{:X} don't fit the file.", cursor.position))
        })?;
        self.limits.add(size)?;
        self.limits.enter()?;

        macro_rules! fill {
            ($values:ident, $read:expr) => {{
                $values.reserve_exact(count as usize);
                for _ in 0..count {
                    $values.push($read);
                }
            }};
        }
        match &mut items {
            Items::Bool(values) => fill!(values, read_bool(cursor, element)?),
            Items::U8(values) => values.extend_from_slice(cursor.slice(count as usize)?),
            Items::I8(values) => fill!(values, i8::from_le_bytes(cursor.bytes()?)),
            Items::I16(values) => fill!(values, read_int(cursor, element)? as i16),
            Items::U16(values) => fill!(values, read_int(cursor, element)? as u16),
            Items::I32(values) => fill!(values, read_int(cursor, element)? as i32),
            Items::U32(values) => fill!(values, read_int(cursor, element)? as u32),
            Items::I64(values) => fill!(values, read_int(cursor, element)? as i64),
            Items::U64(values) => fill!(values, read_int(cursor, element)?),
            Items::F32(values) => fill!(values, read_float(cursor, element)?),
            Items::Vector4(values) => {
                let component = element.element()?;
                fill!(values, read_vector(cursor, component)?)
            }
            Items::Records(values) => fill!(values, self.record(cursor, element)?),
            Items::Values(values) => fill!(values, self.value(cursor, element)?),
        }
        self.limits.leave();
        Ok(items)
    }

    fn record(&mut self, cursor: &mut Cursor, ty: Type<'static>) -> Result<Record> {
        self.limits.enter()?;
        let start = cursor.position;
        if ty.alignment > 0 && !start.is_multiple_of(ty.alignment as usize) {
            return Err(Error::invalid_data(format!("The {ty} at 0x{start:X} is not aligned to {}.", ty.alignment)));
        }

        let mut values = Vec::with_capacity(ty.fields().len());
        // The bytes between fields, and those of fields that aren't serialized, must be 0
        let zeros_to =
            |cursor: &mut Cursor, offset: i32| match (start + offset.max(0) as usize).checked_sub(cursor.position) {
                Some(length) => cursor.zeros(length),
                None => Err(Error::invalid_data(format!("The {ty} at 0x{start:X} is larger than it should be."))),
            };
        for field in ty.fields() {
            zeros_to(cursor, field.offset)?;
            let field_type = ty.field_type(field);
            values.push(if field.is_serialized() {
                self.value(cursor, field_type)?
            } else {
                cursor.zeros(field_type.byte_size())?;
                Value::Unserialized(Box::default())
            });
        }
        zeros_to(cursor, ty.size)?;
        self.limits.leave();
        Ok(Record::from_values(ty, values))
    }

    fn value(&mut self, cursor: &mut Cursor, ty: Type<'static>) -> Result<Value> {
        Ok(match ty.kind() {
            TypeKind::Bool => Value::Bool(read_bool(cursor, ty)?),
            TypeKind::Int => {
                let bits = read_int(cursor, ty)?;
                match ty.int_storage() {
                    IntStorage::I8 => Value::Int((bits as i8).into()),
                    IntStorage::I16 => Value::Int((bits as i16).into()),
                    IntStorage::I32 => Value::Int((bits as i32).into()),
                    IntStorage::I64 => Value::Int(bits as i64),
                    _ => Value::UInt(bits),
                }
            }
            TypeKind::Float if ty.is_double() => {
                let value = f64::from_bits(read_bits(cursor, ty, 8)?);
                // An hkSimdDouble64 repeats its value
                cursor.slice(ty.byte_size() - 8)?;
                Value::Double(value)
            }
            TypeKind::Float => Value::Float(read_float(cursor, ty)?),
            TypeKind::String => Value::String(match ty.fixed_string_length() {
                Some(length) => Some(decode_ascii(cursor.slice(length)?).into()),
                None => {
                    let index = cursor.u64()?;
                    self.string(index)?
                }
            }),
            TypeKind::Pointer => {
                let index = cursor.u64()?;
                self.pointer(ty, index)?
            }
            TypeKind::Record => Value::Record(Box::new(self.record(cursor, ty)?)),
            TypeKind::Array => {
                let items = match ty.array_shape() {
                    ArrayShape::PropertyBag => {
                        cursor.zeros(8)?;
                        return Ok(Value::PropertyBag);
                    }
                    ArrayShape::Any => {
                        let index = cursor.u64()?;
                        return self.pointer(ty, index);
                    }
                    ArrayShape::Vector4 => return Ok(read_vector(cursor, ty.element()?)?.into()),
                    ArrayShape::Quaternion => {
                        let Vector4 { x, y, z, w } = read_vector(cursor, ty.element()?)?;
                        return Ok(Quaternion::new(x, y, z, w).into());
                    }
                    ArrayShape::Matrix3 => return Ok(read_rows::<3>(cursor, ty.element()?)?.into()),
                    ArrayShape::Matrix4 => return Ok(read_rows::<4>(cursor, ty.element()?)?.into()),
                    // An item, then the size and flags that only exist in memory
                    ArrayShape::Array => {
                        let index = cursor.u64()?;
                        cursor.zeros(8)?;
                        self.array(index, ty.element()?)?
                    }
                    ArrayShape::RelArray => {
                        let index = cursor.u32()?;
                        self.array(index.into(), ty.element()?)?
                    }
                    ArrayShape::RelArray32 => {
                        let index = cursor.u32()?;
                        cursor.zeros(4)?;
                        self.array(index.into(), ty.element()?)?
                    }
                    ArrayShape::Fixed(count) => self.items(cursor, ty.element()?, count as u64)?,
                    ArrayShape::SimpleArray | ArrayShape::Unsupported => {
                        return Err(Error::unsupported(format!("Reading arrays of type {} is not supported.", ty.name)))
                    }
                };
                Value::Array(Box::new(Array::new(items)))
            }
            kind => return Err(Error::unsupported(format!("Reading {kind:?} ({ty}) is not supported."))),
        })
    }
}

/// Some booleans are neither 1 nor 0, and any non-zero value counts as true.
fn read_bool(cursor: &mut Cursor, ty: Type) -> Result<bool> {
    match ty.format >> 10 {
        8 => Ok(cursor.bytes::<1>()? != [0]),
        32 => Ok(cursor.u32()? != 0),
        bits => Err(Error::invalid_data(format!("The boolean {ty} has {bits} bits."))),
    }
}

/// A number of up to 8 bytes in the byte order of its type.
fn read_bits(cursor: &mut Cursor, ty: Type, size: usize) -> Result<u64> {
    let bytes = cursor.slice(size)?;
    let add = |value: u64, byte: &u8| value << 8 | u64::from(*byte);
    Ok(if ty.is_big_endian() { bytes.iter().fold(0, add) } else { bytes.iter().rev().fold(0, add) })
}

fn read_int(cursor: &mut Cursor, ty: Type) -> Result<u64> {
    read_bits(cursor, ty, ty.int_storage().size())
}

fn read_float(cursor: &mut Cursor, ty: Type) -> Result<f32> {
    match ty.size {
        // An hkHalf16 is the top 16 bits of a float
        2 => Ok(f32::from_bits((read_bits(cursor, ty, 2)? as u32) << 16)),
        4 => Ok(f32::from_bits(read_bits(cursor, ty, 4)? as u32)),
        16 => {
            // An hkSimdReal repeats its value
            let value = f32::from_bits(read_bits(cursor, ty, 4)? as u32);
            cursor.slice(12)?;
            Ok(value)
        }
        size => Err(Error::invalid_data(format!("The float {ty} has {size} bytes."))),
    }
}

fn read_vector(cursor: &mut Cursor, component: Type) -> Result<Vector4> {
    let mut next = || read_float(cursor, component);
    Ok(Vector4::new(next()?, next()?, next()?, next()?))
}

fn read_rows<const N: usize>(cursor: &mut Cursor, component: Type) -> Result<[Vector4; N]> {
    let mut rows = [Vector4::default(); N];
    for row in &mut rows {
        *row = read_vector(cursor, component)?;
    }
    Ok(rows)
}
