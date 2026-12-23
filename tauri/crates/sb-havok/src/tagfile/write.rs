use super::io::SectionWriter;
use super::types::{index_of, indices_of, write_section, TypeCollector, TypeIndices};
use super::{HavokCompendium, TagfileDialect, TagfileSource, MEMBER_EXTRA_VALUES_2019};
use crate::reflection::{ArrayShape, IntStorage, Type, TypeKind, TypeRegistry};
use crate::value::{Items, ObjectGraph, ObjectId, Record, Value};
use sb_io::encoding::encode_ascii;
use sb_io::{Error, Quaternion, Result, Vector4, Writer};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

/// Writes a tagfile. Any object can be the root, but games expect an hkRootLevelContainer.
///
/// Its types come from the compendium if that has them all, then from the TYPE section of the source if that has, and
/// else are written out from the registry (each step as the dialect allows).
pub fn write(
    objects: &ObjectGraph,
    root: ObjectId,
    dialect: &TagfileDialect,
    source: Option<&TagfileSource>,
    compendium: Option<&HavokCompendium>,
) -> Result<Vec<u8>> {
    let mut writer = SectionWriter::default();
    writer.begin("TAG0");
    writer.begin("SDKV");
    writer.bw.write_ascii(dialect.sdk_version, false);
    writer.end()?;

    writer.begin("DATA");
    let data_start = writer.bw.position();
    let mut state = State::new(objects, dialect, &mut writer.bw);
    state.write_objects(root)?;
    let State { items, types, patches, .. } = state;
    if dialect.pad_data_to_16 {
        writer.bw.pad(16)?;
    }
    writer.end()?;

    let mut top_level = Vec::new();
    let mut seen = HashSet::new();
    for ty in items.iter().map(|i| i.ty).chain(patches.iter().map(|(ty, _)| *ty)) {
        if seen.insert(ty.key()) {
            top_level.push(ty);
        }
    }
    let has_all = |indices: &TypeIndices| top_level.iter().all(|ty| indices.contains_key(&ty.key()));

    let in_compendium = (compendium.filter(|_| dialect.write_compendium_reference))
        .map(|compendium| (compendium, indices_of(&compendium.types)))
        .filter(|(_, indices)| has_all(indices));
    let in_section = match source {
        Some(TagfileSource::Types(section)) if dialect.reuse_type_section => {
            Some((section, indices_of(&section.types))).filter(|(_, indices)| has_all(indices))
        }
        _ => None,
    };
    let indices = if let Some((compendium, indices)) = in_compendium {
        let id = match source {
            Some(TagfileSource::Compendium(id)) if compendium.ids.contains(id) => Some(id),
            _ => compendium.ids.first(),
        };
        let id = id.ok_or_else(|| Error::invalid_operation("The compendium has no id to refer to it by."))?;
        writer.begin("TCRF");
        writer.bw.write_u64s(&[*id, 0, 0]);
        writer.end()?;
        indices
    } else if let Some((section, indices)) = in_section {
        writer.bw.write_bytes(&section.bytes);
        indices
    } else {
        let read = match source {
            Some(TagfileSource::Types(section)) => Some(&section.member_extra_values),
            _ => compendium.map(|c| &c.member_extra_values),
        };
        let extra_values = |name: &str| known_extra_value(name).or_else(|| read?.get(name).copied());
        write_section(&mut writer, dialect, &types.types, &top_level, &extra_values)?
    };

    writer.begin("INDX");
    writer.begin("ITEM");
    writer.bw.write_i32s(&[0; 3]);
    for item in &items {
        writer.bw.write_i32(index_of(&indices, item.ty)? | (item.kind as i32) << 28);
        // Sections can't be large enough for these to be cut
        writer.bw.write_i32((item.offset - data_start) as i32);
        writer.bw.write_i32(item.count as i32);
    }
    writer.end()?;

    if !(dialect.compact_patches && patches.is_empty()) {
        writer.begin("PTCH");
        let mut patches = (patches.into_iter())
            .map(|(ty, positions)| Ok((index_of(&indices, ty)?, positions)))
            .collect::<Result<Vec<_>>>()?;
        if dialect.compact_patches {
            patches.sort_by_key(|(index, _)| *index);
        }
        for (index, mut positions) in patches {
            positions.sort();
            writer.bw.write_i32(index);
            writer.bw.write_i32(positions.len() as i32);
            positions.iter().for_each(|position| writer.bw.write_u32((position - data_start) as u32));
        }
        writer.end()?;
    }
    writer.end()?;
    writer.end()?;
    writer.bw.finish()
}

/// Writes a type compendium. The registry is not needed for one that is written as it was read.
pub fn write_compendium(compendium: &HavokCompendium, dialect: &TagfileDialect) -> Result<Vec<u8>> {
    let mut writer = SectionWriter::default();
    writer.begin("TCM0");
    writer.begin("TCID");
    writer.bw.write_u64s(&compendium.ids);
    writer.end()?;

    match &compendium.type_section_bytes {
        Some(bytes) if dialect.reuse_type_section => writer.bw.write_bytes(bytes),
        _ => {
            // Every type the types refer to is written too, as types written out from the registry describe all of
            // their members
            let mut types: Vec<_> = compendium.types.iter().flatten().copied().collect();
            let mut collector = TypeCollector::default();
            types.iter().for_each(|ty| collector.add(*ty));
            let listed: HashSet<u32> = types.iter().map(|ty| ty.key()).collect();
            types.extend(collector.types.into_iter().filter(|ty| !listed.contains(&ty.key())));

            let read = &compendium.member_extra_values;
            let extra_values = |name: &str| known_extra_value(name).or_else(|| read.get(name).copied());
            write_section(&mut writer, dialect, &types, &compendium.top_level_types, &extra_values)?;
        }
    }
    writer.end()?;
    writer.bw.finish()
}

fn known_extra_value(name: &str) -> Option<u64> {
    MEMBER_EXTRA_VALUES_2019.iter().find(|(known, _)| *known == name).map(|(_, value)| *value)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemKind {
    Pointer = 1,
    Array = 2,
}

/// What an item holds.
#[derive(Clone, Copy)]
enum Content<'a> {
    Object(ObjectId),
    Array(&'a Items),
    String(&'a Arc<str>),
}

struct Item<'a> {
    ty: Type<'static>,
    kind: ItemKind,
    offset: i64,
    count: usize,
    content: Content<'a>,
}

/// A pointer in the item being written, to an item that has no number yet.
struct Reference<'a> {
    ty: Type<'static>,
    position: i64,
    content: Content<'a>,
    /// 4 for hkRelArray.
    pointer_size: u8,
}

/// Tells the strings that have an item apart: by text, or by allocation.
#[derive(PartialEq, Eq, Hash)]
enum StringKey<'a> {
    Text(&'a str),
    Allocation(*const u8),
}

struct State<'a, 'w> {
    objects: &'a ObjectGraph,
    registry: &'static TypeRegistry,
    dialect: &'a TagfileDialect,
    bw: &'w mut Writer,
    /// Without the null item, so item 1 is the first.
    items: Vec<Item<'a>>,
    object_items: HashMap<ObjectId, u64>,
    string_items: HashMap<StringKey<'a>, u64>,
    /// Every type the objects need.
    types: TypeCollector,
    /// The positions of the pointers of each type, in the order the types were found.
    patches: Vec<(Type<'static>, Vec<i64>)>,
    patch_indices: HashMap<u32, usize>,
    pending: Vec<Reference<'a>>,
}

impl<'a, 'w> State<'a, 'w> {
    fn new(objects: &'a ObjectGraph, dialect: &'a TagfileDialect, bw: &'w mut Writer) -> Self {
        Self {
            objects,
            registry: objects.registry(),
            dialect,
            bw,
            items: Vec::new(),
            object_items: HashMap::new(),
            string_items: HashMap::new(),
            types: TypeCollector::default(),
            patches: Vec::new(),
            patch_indices: HashMap::new(),
            pending: Vec::new(),
        }
    }

    fn get(&self, id: ObjectId) -> Result<&'a Record> {
        self.objects.get(id).ok_or_else(|| {
            Error::invalid_operation(format!("There is no object {}, but something points to it.", id.0))
        })
    }

    fn write_objects(&mut self, root: ObjectId) -> Result<()> {
        let ty = self.registry.object_type(self.get(root)?.ty());
        self.types.add(ty);
        self.number(ty, Content::Object(root));

        if !self.dialect.sdk_item_order {
            let mut index = 0;
            while index < self.items.len() {
                self.write_item(index)?;
                index += 1;
            }
            return Ok(());
        }

        // Objects that are pointed to are written in the order they are found, each followed by the arrays and strings
        // it owns, breadth first, as the 2019 SDK does
        let mut pointed = VecDeque::from([0]);
        while let Some(object) = pointed.pop_front() {
            let mut owned = VecDeque::from([object]);
            while let Some(index) = owned.pop_front() {
                let first_new = self.items.len();
                self.write_item(index)?;
                for (item, index) in self.items[first_new..].iter().zip(first_new..) {
                    if item.kind == ItemKind::Pointer { &mut pointed } else { &mut owned }.push_back(index);
                }
            }
        }
        Ok(())
    }

    fn write_item(&mut self, index: usize) -> Result<()> {
        let Item { ty, kind, content, .. } = self.items[index];
        let alignment = match (content, kind) {
            (Content::String(_), _) => 2,
            (_, ItemKind::Array) if self.dialect.align_arrays_to_16 => ty.alignment.max(16),
            _ => ty.alignment,
        };
        self.bw.pad(alignment.max(1).into())?;
        let offset = self.bw.position();
        self.items[index].offset = offset;
        match content {
            Content::Object(id) => self.record(ty, self.get(id)?)?,
            Content::Array(items) => self.write_items(ty, items)?,
            Content::String(text) => {
                // Characters outside Latin-1 lose their high byte, as in the C# library
                let mut bytes: Vec<u8> = text.encode_utf16().map(|unit| unit as u8).collect();
                bytes.push(0);
                self.bw.write_bytes(&bytes);
            }
        }

        // Number what the item refers to by member, then by array element, with strings last
        let element_size = i64::from(ty.size.max(1));
        let mut references = std::mem::take(&mut self.pending);
        references.sort_by_key(|r| {
            let position = r.position - offset;
            (matches!(r.content, Content::String(_)), position % element_size, position / element_size)
        });
        for reference in references {
            let number = match self.find(reference.content) {
                Some(number) => number,
                None => self.number(reference.ty, reference.content),
            };
            self.bw.step_in(reference.position)?;
            self.write_pointer(number, reference.pointer_size);
            self.bw.step_out()?;
        }
        Ok(())
    }

    fn string_key(&self, text: &'a Arc<str>) -> Option<StringKey<'a>> {
        if self.dialect.merge_equal_strings || (text.is_empty() && self.dialect.share_empty_strings) {
            Some(StringKey::Text(text))
        } else if text.is_empty() {
            None
        } else {
            Some(StringKey::Allocation(text.as_ptr()))
        }
    }

    /// The number of the item that holds something already. Arrays belong to one field, so they never have one.
    fn find(&self, content: Content<'a>) -> Option<u64> {
        match content {
            Content::Object(id) => self.object_items.get(&id).copied(),
            Content::String(text) => self.string_items.get(&self.string_key(text)?).copied(),
            Content::Array(_) => None,
        }
    }

    /// Adds an item.
    fn number(&mut self, ty: Type<'static>, content: Content<'a>) -> u64 {
        let number = self.items.len() as u64 + 1;
        let (kind, count) = match content {
            Content::Object(id) => {
                self.object_items.insert(id, number);
                (ItemKind::Pointer, 1)
            }
            Content::Array(items) => (ItemKind::Array, items.len()),
            Content::String(text) => {
                if let Some(key) = self.string_key(text) {
                    self.string_items.insert(key, number);
                }
                (ItemKind::Array, text.encode_utf16().count() + 1)
            }
        };
        self.items.push(Item { ty, kind, offset: 0, count, content });
        number
    }

    /// Writes a pointer to an item, whose type is given. The pointer's own type is what patches are grouped by.
    fn reference(
        &mut self,
        pointer_type: Option<Type<'static>>,
        ty: Type<'static>,
        content: Content<'a>,
        pointer_size: u8,
    ) {
        self.types.add(ty);
        let position = self.bw.position();
        let number = match self.find(content) {
            Some(number) => number,
            None if self.dialect.sdk_item_order => {
                self.pending.push(Reference { ty, position, content, pointer_size });
                0
            }
            None => self.number(ty, content),
        };
        if let Some(ty) = pointer_type {
            let index = *self.patch_indices.entry(ty.key()).or_insert_with(|| {
                self.patches.push((ty, Vec::new()));
                self.patches.len() - 1
            });
            self.patches[index].1.push(position);
        }
        self.write_pointer(number, pointer_size);
    }

    fn write_pointer(&mut self, number: u64, size: u8) {
        if size == 4 {
            self.bw.write_u32(number as u32);
        } else {
            self.bw.write_u64(number);
        }
    }

    fn record(&mut self, ty: Type<'static>, record: &'a Record) -> Result<()> {
        if self.registry.object_type(record.ty()) != self.registry.object_type(ty)
            || record.values().len() != ty.fields().len()
        {
            return Err(Error::invalid_operation(format!("A {} is where a {ty} should be.", record.ty())));
        }

        let start = self.bw.position();
        for (field, value) in ty.fields().iter().zip(record.values()) {
            self.zeros_to(ty, start + i64::from(field.offset))?;
            let field_type = ty.field_type(field);
            if field.is_serialized() {
                self.value(field_type, value)?;
            } else {
                self.bw.write_pattern(field_type.byte_size(), 0);
            }
        }
        self.zeros_to(ty, start + i64::from(ty.size))
    }

    fn zeros_to(&mut self, ty: Type, position: i64) -> Result<()> {
        let length = usize::try_from(position - self.bw.position());
        let length = length.map_err(|_| Error::invalid_operation(format!("The fields of {ty} overlap.")))?;
        self.bw.write_pattern(length, 0);
        Ok(())
    }

    fn value(&mut self, ty: Type<'static>, value: &'a Value) -> Result<()> {
        match (ty.kind(), value) {
            (TypeKind::Bool, Value::Bool(v)) => self.bool(ty, *v),
            (TypeKind::Int, Value::Int(v)) => self.int(ty, *v as u64),
            (TypeKind::Int, Value::UInt(v)) => self.int(ty, *v),
            (TypeKind::Float, Value::Float(v)) if !ty.is_double() => self.float(ty, *v)?,
            (TypeKind::Float, Value::Double(v)) if ty.is_double() => {
                for _ in 0..ty.byte_size() / 8 {
                    self.bits(ty, v.to_bits(), 8);
                }
            }
            (TypeKind::String, Value::String(text)) => self.string(ty, text.as_ref())?,
            (TypeKind::Pointer, Value::Pointer(target)) => self.pointer(ty, *target)?,
            (TypeKind::Record, Value::Record(record)) => self.record(ty, record)?,
            (TypeKind::Array, value) => self.array(ty, value)?,
            _ => return Err(wrong_value(ty, value)),
        }
        Ok(())
    }

    fn bool(&mut self, ty: Type, value: bool) {
        match ty.format >> 10 {
            8 => self.bw.write_bool(value),
            32 => self.bits(ty, value.into(), 4),
            _ => {}
        }
    }

    /// Writes the low bytes of a number in the byte order of its type.
    fn bits(&mut self, ty: Type, bits: u64, size: usize) {
        if ty.is_big_endian() {
            self.bw.write_bytes(&bits.to_be_bytes()[8 - size..]);
        } else {
            self.bw.write_bytes(&bits.to_le_bytes()[..size]);
        }
    }

    fn int(&mut self, ty: Type, bits: u64) {
        self.bits(ty, bits, ty.int_storage().size());
    }

    fn float(&mut self, ty: Type, value: f32) -> Result<()> {
        let bits = value.to_bits();
        match ty.size {
            2 => self.bits(ty, (bits >> 16).into(), 2),
            4 => self.bits(ty, bits.into(), 4),
            16 => (0..4).for_each(|_| self.bits(ty, bits.into(), 4)),
            size => return Err(Error::invalid_operation(format!("The float {ty} has {size} bytes."))),
        }
        Ok(())
    }

    fn string(&mut self, ty: Type<'static>, text: Option<&'a Arc<str>>) -> Result<()> {
        if let Some(length) = ty.fixed_string_length() {
            let text = text.filter(|text| text.encode_utf16().count() == length).ok_or_else(|| {
                Error::invalid_operation(format!("The text of a {ty} must have exactly {length} characters."))
            })?;
            self.bw.write_bytes(&encode_ascii(text));
        } else if let Some(text) = text {
            let char_type = self.registry.get("char").ok_or_else(|| {
                Error::invalid_operation(format!("The {} registry has no char type.", self.registry.sdk_version()))
            })?;
            self.reference(Some(ty), char_type, Content::String(text), 8);
        } else {
            self.bw.write_u64(0);
        }
        Ok(())
    }

    fn pointer(&mut self, ty: Type<'static>, target: Option<ObjectId>) -> Result<()> {
        match target {
            None => self.bw.write_u64(0),
            Some(target) => {
                let class = self.get(target)?.ty();
                if !self.registry.can_point_to(ty, class) {
                    return Err(Error::invalid_operation(format!("A {ty} can't point at a {class}.")));
                }
                let target_type = self.registry.object_type(class);
                self.reference(Some(ty), target_type, Content::Object(target), 8);
            }
        }
        Ok(())
    }

    fn vector(&mut self, component: Type, Vector4 { x, y, z, w }: Vector4) -> Result<()> {
        [x, y, z, w].into_iter().try_for_each(|v| self.float(component, v))
    }

    fn array(&mut self, ty: Type<'static>, value: &'a Value) -> Result<()> {
        match (ty.array_shape(), value) {
            (ArrayShape::PropertyBag, _) => self.bw.write_u64(0),
            (ArrayShape::Any, Value::Pointer(target)) => self.pointer(ty, *target)?,
            (ArrayShape::Vector4, Value::Vector4(v)) => self.vector(ty.element()?, *v)?,
            (ArrayShape::Quaternion, Value::Quaternion(Quaternion { x, y, z, w })) => {
                self.vector(ty.element()?, Vector4::new(*x, *y, *z, *w))?
            }
            (ArrayShape::Matrix3, Value::Matrix3(rows)) => {
                rows.iter().try_for_each(|row| self.vector(ty.element()?, *row))?
            }
            (ArrayShape::Matrix4, Value::Matrix4(rows)) => {
                rows.iter().try_for_each(|row| self.vector(ty.element()?, *row))?
            }
            (ArrayShape::Fixed(count), Value::Array(array)) => {
                if array.items.len() != count {
                    return Err(Error::invalid_operation(format!("A {ty} can't have {} elements.", array.items.len())));
                }
                self.write_items(ty.element()?, &array.items)?;
            }
            (shape @ (ArrayShape::Array | ArrayShape::RelArray | ArrayShape::RelArray32), Value::Array(array)) => {
                // 2019 files only have patches for the 32-bit offsets
                let patched = shape != ArrayShape::RelArray || self.dialect.patch_rel_arrays;
                let pointer_size = if shape == ArrayShape::Array { 8 } else { 4 };
                if array.items.is_empty() {
                    self.write_pointer(0, pointer_size);
                } else {
                    let content = Content::Array(&array.items);
                    self.reference(patched.then_some(ty), ty.element()?, content, pointer_size);
                }
                match shape {
                    ArrayShape::Array => self.bw.write_u64(0),
                    ArrayShape::RelArray32 => self.bw.write_u32(0),
                    _ => {}
                }
            }
            (ArrayShape::SimpleArray | ArrayShape::Unsupported, _) => {
                return Err(Error::unsupported(format!("Writing arrays of type {} is not supported.", ty.name)))
            }
            _ => return Err(wrong_value(ty, value)),
        }
        Ok(())
    }

    fn write_items(&mut self, element: Type<'static>, items: &'a Items) -> Result<()> {
        if std::mem::discriminant(items) != std::mem::discriminant(&Items::empty(element)) {
            return Err(Error::invalid_operation(format!("An array of {element} holds elements of another type.")));
        }
        macro_rules! ints {
            ($values:expr) => {
                match element.int_storage() {
                    IntStorage::I8 | IntStorage::U8 => $values.iter().for_each(|v| self.bw.write_u8(*v as u8)),
                    _ => $values.iter().for_each(|v| self.int(element, *v as u64)),
                }
            };
        }
        match items {
            Items::Bool(values) => values.iter().for_each(|v| self.bool(element, *v)),
            Items::I8(values) => ints!(values),
            Items::U8(values) => self.bw.write_bytes(values),
            Items::I16(values) => ints!(values),
            Items::U16(values) => ints!(values),
            Items::I32(values) => ints!(values),
            Items::U32(values) => ints!(values),
            Items::I64(values) => ints!(values),
            Items::U64(values) => ints!(values),
            Items::F32(values) => values.iter().try_for_each(|v| self.float(element, *v))?,
            Items::Vector4(values) => {
                let component = element.element()?;
                values.iter().try_for_each(|v| self.vector(component, *v))?
            }
            Items::Records(records) => records.iter().try_for_each(|r| self.record(element, r))?,
            Items::Values(values) => values.iter().try_for_each(|v| self.value(element, v))?,
        }
        Ok(())
    }
}

fn wrong_value(ty: Type, value: &Value) -> Error {
    Error::invalid_operation(format!("A {ty} can't be written from {}.", value.describe()))
}
