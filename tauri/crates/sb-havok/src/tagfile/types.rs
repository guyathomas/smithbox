//! The TYPE section: names, bodies and hashes of the types a file uses.

use super::io::{Cursor, SectionWriter};
use super::{MemberExtraValues, TagfileDialect};
use crate::limits::Limits;
use crate::reflection::{optional, type_flags, Interface, Member, TemplateParameter, TemplateValue, Type, TypeData};
use sb_io::{Error, Result};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

const EXTRA_VALUE: i32 = 0x80;

/// The types as the file describes them, only holding what they declare themselves. The first is the null type.
pub(super) struct Declared {
    pub types: Vec<TypeData>,
    pub member_extra_values: MemberExtraValues,
}

/// Reads the sections up to the hashes.
pub(super) fn read_declared(cursor: &mut Cursor, limits: &mut Limits) -> Result<Declared> {
    // Space for the pointers of files loaded in place
    let pointers = cursor.enter("TPTR")?;
    cursor.exit(&pointers)?;

    let type_strings = read_strings(cursor)?;
    let mut types = read_names(cursor, &type_strings)?;
    let field_strings = read_strings(cursor)?;
    let member_extra_values = read_bodies(cursor, &mut types, &field_strings, limits)?;
    Ok(Declared { types, member_extra_values })
}

fn read_strings(cursor: &mut Cursor) -> Result<Vec<Arc<str>>> {
    let section = cursor.enter(&cursor.section_id()?)?;
    let mut strings = Vec::new();
    while cursor.position < section.end && cursor.data[cursor.position] != 0xFF {
        strings.push(cursor.c_string()?.into());
    }
    cursor.position = section.end;
    Ok(strings)
}

fn read_names(cursor: &mut Cursor, strings: &[Arc<str>]) -> Result<Vec<TypeData>> {
    let section = cursor.enter(if cursor.section_id()? == "TNAM" { "TNAM" } else { "TNA1" })?;
    let count = cursor.var_uint()?;
    // The null type is counted but not stored; every other one takes two bytes at least
    if count == 0 || count > (section.end - cursor.position.min(section.end)) as u64 / 2 + 1 {
        return Err(Error::invalid_data(format!("The tagfile can't have {count} types.")));
    }
    let count = count as usize;
    let mut types = Vec::with_capacity(count);
    types.push(TypeData { name: "NULL".into(), flags: type_flags::NON_SERIALIZABLE, ..TypeData::default() });
    while types.len() < count {
        let (_, name) = cursor.var_index(strings, "type string")?;
        let mut ty = TypeData { name: name.clone(), ..TypeData::default() };
        let parameters = cursor.var_uint()?;
        for _ in 0..parameters {
            let (_, name) = cursor.var_index(strings, "type string")?;
            let value = cursor.var_int()?;
            let value = match name.as_bytes().first() {
                Some(b't') if usize::try_from(value).is_ok_and(|v| v < count) => TemplateValue::Type(value as u32),
                Some(b't') => return Err(Error::invalid_data(format!("The tagfile has no type {value}."))),
                Some(b'v') => TemplateValue::Value(value),
                _ => return Err(Error::invalid_data(format!("\"{name}\" is neither a type nor a value parameter."))),
            };
            ty.template_parameters.push(TemplateParameter { name: name[1..].into(), value });
        }
        types.push(ty);
    }
    cursor.exit(&section)?;
    Ok(types)
}

fn read_bodies(
    cursor: &mut Cursor,
    types: &mut [TypeData],
    strings: &[Arc<str>],
    limits: &mut Limits,
) -> Result<MemberExtraValues> {
    let mut extra_values = MemberExtraValues::new();
    let section = cursor.enter(if cursor.section_id()? == "TBOD" { "TBOD" } else { "TBDY" })?;
    // 2019 files don't store a body for every type
    while cursor.position < section.end {
        let (index, _) = cursor.var_index(types, "type")?;
        if index == 0 {
            // Padding at the end of the section
            continue;
        }
        // Taken out while the others are checked against
        let mut ty = std::mem::take(&mut types[index]);
        let reference = |cursor: &mut Cursor| -> Result<u32> { Ok(cursor.var_index(types, "type")?.0 as u32) };

        let parent = reference(cursor)?;
        if parent > 0 {
            ty.parent = Some(parent);
        }
        ty.optionals = cursor.var_int()?;
        let has = |component| ty.optionals & component != 0;
        let (members, interfaces) = (has(optional::MEMBERS), has(optional::INTERFACES));
        if has(optional::ATTRIBUTES) {
            return Err(Error::unsupported("Type attributes are not supported."));
        }
        if has(optional::FORMAT) {
            ty.format = cursor.var_int()?;
        }
        if ty.optionals & optional::SUB_TYPE != 0 {
            ty.sub_type = Some(reference(cursor)?).filter(|index| *index > 0);
        }
        if ty.optionals & optional::VERSION != 0 {
            ty.version = cursor.var_uint()?;
        }
        if ty.optionals & optional::SIZE_ALIGN != 0 {
            ty.size = cursor.var_int()?;
            ty.alignment = cursor.var_int()?;
        }
        if ty.optionals & optional::FLAGS != 0 {
            ty.flags = cursor.var_int()?;
        }

        if members {
            // The two high bytes are the number of properties
            let count = cursor.var_uint()? as u32;
            limits.add(u64::from(count >> 16) * size_of::<Option<Member>>() as u64)?;
            ty.properties = vec![None; (count >> 16) as usize];
            for _ in 0..count & 0xFFFF {
                let (_, name) = cursor.var_index(strings, "field string")?;
                let mut flags = cursor.var_int()?;
                if flags & EXTRA_VALUE != 0 {
                    let value = cursor.var_uint()?;
                    extra_values.entry(format!("{}.{name}", ty.name)).or_insert(value);
                    flags &= !EXTRA_VALUE;
                }
                let offset = cursor.var_int()?;
                ty.fields.push(Member { name: name.clone(), flags, offset, ty: reference(cursor)? });
            }
        }
        if interfaces {
            for _ in 0..cursor.var_uint()? {
                let interface = reference(cursor)?;
                ty.interfaces.push(Interface { ty: interface, offset: cursor.var_int()?.into() });
            }
        }
        types[index] = ty;
    }
    cursor.position = section.end;
    Ok(extra_values)
}

/// Reads the hashes, if the file has any: type index and hash.
pub(super) fn read_hashes(cursor: &mut Cursor, type_count: usize) -> Result<Vec<(usize, u32)>> {
    let mut hashes = Vec::new();
    if cursor.section_id()? == "THSH" {
        let section = cursor.enter("THSH")?;
        for _ in 0..cursor.var_uint()? {
            let index = cursor.var_uint()?;
            if index >= type_count as u64 {
                return Err(Error::invalid_data(format!("The tagfile has a hash for type {index}, which it lacks.")));
            }
            hashes.push((index as usize, cursor.u32()?));
        }
        cursor.position = section.end;
    }
    Ok(hashes)
}

/// Types in the order they are found, each once.
#[derive(Default)]
pub(super) struct TypeCollector {
    pub types: Vec<Type<'static>>,
    seen: HashSet<u32>,
}

impl TypeCollector {
    /// Adds a type and every type it refers to, breadth first.
    pub fn add(&mut self, ty: Type<'static>) {
        let mut queue = VecDeque::from([ty]);
        while let Some(ty) = queue.pop_front() {
            if !self.seen.insert(ty.key()) {
                continue;
            }
            self.types.push(ty);

            queue.extend(ty.parent());
            queue.extend(ty.sub_type());
            for parameter in &ty.data().template_parameters {
                if let TemplateValue::Type(argument) = parameter.value {
                    queue.push_back(ty.resolve(argument));
                }
            }
            queue.extend(own_fields(ty).iter().map(|f| ty.field_type(f)));
            queue.extend(ty.data().interfaces.iter().map(|i| ty.resolve(i.ty)));
        }
    }
}

fn own_fields(ty: Type<'static>) -> &'static [Member] {
    let inherited = ty.parent().map_or(0, |p| p.fields().len());
    ty.fields().get(inherited..).unwrap_or_default()
}

/// The indices of types in a file, by [`Type::key`].
pub(super) type TypeIndices = HashMap<u32, i32>;

pub(super) fn indices_of(types: &[Option<Type<'static>>]) -> TypeIndices {
    let mut indices = TypeIndices::new();
    for (ty, index) in types.iter().zip(0..) {
        if let Some(ty) = ty {
            indices.entry(ty.key()).or_insert(index);
        }
    }
    indices
}

pub(super) fn index_of(indices: &TypeIndices, ty: Type) -> Result<i32> {
    let index = indices.get(&ty.key()).copied();
    index.ok_or_else(|| Error::invalid_operation(format!("The type {ty} is missing from the types to write.")))
}

/// Writes a TYPE section from the registry.
pub(super) fn write_section(
    writer: &mut SectionWriter,
    dialect: &TagfileDialect,
    types: &[Type<'static>],
    top_level: &[Type<'static>],
    extra_values: &dyn Fn(&str) -> Option<u64>,
) -> Result<TypeIndices> {
    // The null type is counted but not stored
    let mut indices = TypeIndices::new();
    for (ty, index) in types.iter().zip(1..) {
        if indices.insert(ty.key(), index).is_some() {
            return Err(Error::invalid_operation(format!("The type {ty} is listed twice.")));
        }
    }

    writer.begin("TYPE");
    writer.begin("TPTR");
    writer.bw.write_pattern((types.len() + 1) * 8, 0);
    writer.end()?;

    let mut strings = Strings::begin(writer, dialect.type_strings_section);
    for ty in types {
        strings.add(&ty.name, "");
        for parameter in &ty.data().template_parameters {
            // The names section refers to the name without its prefix
            let is_type = matches!(parameter.value, TemplateValue::Type(_));
            strings.add(&parameter.name, if is_type { "t" } else { "v" });
        }
    }
    let type_strings = strings.end(dialect)?;

    writer.begin(dialect.type_names_section);
    writer.var_uint(types.len() as u64 + 1);
    for ty in types {
        writer.var_uint(type_strings[&ty.name]);
        writer.var_uint(ty.data().template_parameters.len() as u64);
        for parameter in &ty.data().template_parameters {
            writer.var_uint(type_strings[&parameter.name]);
            writer.var_int(
                match parameter.value {
                    TemplateValue::Value(value) => value,
                    TemplateValue::Type(argument) => index_of(&indices, ty.resolve(argument))?,
                }
                .into(),
            );
        }
    }
    writer.bw.pad(4)?;
    writer.end()?;

    let mut strings = Strings::begin(writer, dialect.field_strings_section);
    for ty in types {
        ty.fields().iter().for_each(|field| strings.add(&field.name, ""));
    }
    let field_strings = strings.end(dialect)?;

    writer.begin(dialect.type_bodies_section);
    for ty in types {
        write_body(writer, dialect, *ty, &indices, &field_strings, extra_values)?;
    }
    writer.bw.pad(4)?;
    writer.end()?;

    writer.begin("THSH");
    writer.var_uint(top_level.len() as u64);
    for ty in top_level {
        let hash = ty.hash.ok_or_else(|| {
            Error::invalid_operation(format!("The type {ty} has no hash and can't be written as a top level type."))
        })?;
        writer.var_int(index_of(&indices, *ty)?.into());
        writer.bw.write_u32(hash);
    }
    writer.bw.pad(4)?;
    writer.end()?;

    writer.begin("TPAD");
    writer.bw.pad(4)?;
    writer.end()?;
    writer.end()?;
    Ok(indices)
}

fn write_body(
    writer: &mut SectionWriter,
    dialect: &TagfileDialect,
    ty: Type<'static>,
    indices: &TypeIndices,
    field_strings: &HashMap<Arc<str>, u64>,
    extra_values: &dyn Fn(&str) -> Option<u64>,
) -> Result<()> {
    let index = |ty: Option<Type>| ty.map_or(Ok(0), |ty| index_of(indices, ty)).map(i64::from);
    writer.var_int(index(Some(ty))?);
    writer.var_int(index(ty.parent())?);

    let has = |component| ty.optionals & component != 0;
    writer.var_int(ty.optionals.into());
    if has(optional::FORMAT) {
        writer.var_int(ty.format.into());
    }
    if has(optional::SUB_TYPE) {
        writer.var_int(index(ty.sub_type())?);
    }
    if has(optional::VERSION) {
        writer.var_uint(ty.version);
    }
    if has(optional::SIZE_ALIGN) {
        writer.var_int(ty.size.into());
        writer.var_int(ty.alignment.into());
    }
    if has(optional::FLAGS) {
        writer.var_int(ty.flags.into());
    }

    if has(optional::MEMBERS) {
        let fields = own_fields(ty);
        writer.var_uint(u64::from((fields.len() as u32 & 0xFFFF) | (ty.properties.len() as u32) << 16));
        for field in fields {
            writer.var_uint(field_strings[&field.name]);
            // They are read by the type's name but looked up by its identity, as in the C# library
            let extra = if dialect.member_extra_values { extra_values(&format!("{ty}.{}", field.name)) } else { None };
            if let Some(extra) = extra {
                writer.var_int((field.flags | EXTRA_VALUE).into());
                writer.var_uint(extra);
            } else {
                writer.var_int(field.flags.into());
            }
            writer.var_int(field.offset.into());
            writer.var_int(index(Some(ty.field_type(field)))?);
        }
    }
    if has(optional::INTERFACES) {
        let inherited = ty.parent().map_or(0, |p| p.interfaces.len());
        let interfaces = ty.data().interfaces.get(inherited..).unwrap_or_default();
        writer.var_uint(interfaces.len() as u64);
        for interface in interfaces {
            writer.var_int(index(Some(ty.resolve(interface.ty)))?);
            writer.var_int(interface.offset);
        }
    }
    if has(optional::ATTRIBUTES) {
        return Err(Error::unsupported("Type attributes are not supported."));
    }
    Ok(())
}

/// A section of strings, each written once.
struct Strings<'w> {
    writer: &'w mut SectionWriter,
    indices: HashMap<Arc<str>, u64>,
}

impl<'w> Strings<'w> {
    fn begin(writer: &'w mut SectionWriter, section: &str) -> Self {
        writer.begin(section);
        Self { writer, indices: HashMap::new() }
    }

    fn add(&mut self, text: &Arc<str>, prefix: &str) {
        let next = self.indices.len() as u64;
        if let std::collections::hash_map::Entry::Vacant(entry) = self.indices.entry(text.clone()) {
            entry.insert(next);
            self.writer.bw.write_ascii(prefix, false);
            self.writer.bw.write_ascii(text, true);
        }
    }

    fn end(self, dialect: &TagfileDialect) -> Result<HashMap<Arc<str>, u64>> {
        self.writer.pad_with(dialect.string_padding);
        self.writer.end()?;
        Ok(self.indices)
    }
}
