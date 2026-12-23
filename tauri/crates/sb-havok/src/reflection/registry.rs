//! The type registry of an SDK, loaded from its XML and any number of overlays.

use super::builder;
use super::types::{
    member_flags, Interface, Member, Preset, TemplateParameter, TemplateValue, Type, TypeData, TypeKind, TypeTable,
};
use quick_xml::events::{BytesStart, Event};
use quick_xml::XmlVersion;
use sb_io::{Error, Result};
use std::collections::HashMap;
use std::sync::Arc;

/// The type each generic C# class writes itself as, where the registry has several instantiations of one Havok
/// template that the C# classes can't tell apart (`hkHandle<hkUint32, -1>` and `hkHandle<unsigned int, 2147483647>`
/// are both `hkHandle<uint>`). Written by tauri/parity (HavokFixtures): a version in brackets, then pairs.
const CLASS_ALIASES: &str = include_str!("class_aliases.txt");

/// The Havok types of one SDK version.
#[derive(Debug)]
pub struct TypeRegistry {
    table: TypeTable,
    sdk_version: String,
    overlays: Vec<String>,
    by_class_name: HashMap<String, u32>,
    class_aliases: HashMap<u32, u32>,
}

impl TypeRegistry {
    /// Loads a registry, then applies each overlay in order. Each overlay type replaces the base type with the same
    /// Id, and must have the same name. Type references in an overlay use the base registry's Ids.
    pub fn from_xml(registry: &[u8], overlays: &[&[u8]]) -> Result<Self> {
        let mut base = parse(registry)?;
        let mut games = Vec::new();
        for overlay in overlays {
            let overlay = parse(overlay)?;
            games.push(overlay.game.clone());
            apply_overlay(&mut base, overlay)?;
        }

        if !base.serialized_optionals {
            let map = if base.version.starts_with("2019") { OPTIONAL_BITS_2019 } else { OPTIONAL_BITS_2018 };
            for (_, entry) in &mut base.types {
                let runtime = entry.data.optionals;
                entry.data.optionals = map.iter().fold(0, |bits, (from, to)| bits | ((runtime >> from) & 1) << to);
            }
        }

        // Ids count up from 1, and 0 means no type
        let count = base.types.len();
        let mut types: Vec<Option<TypeData>> = (0..count).map(|_| None).collect();
        for (id, entry) in base.types {
            match id.checked_sub(1).and_then(|i| types.get_mut(i as usize)) {
                Some(slot @ None) => *slot = Some(entry.data),
                Some(_) => return Err(Error::invalid_data(format!("The type Id {id} is used twice."))),
                None => return Err(Error::invalid_data(format!("The type Id {id} is not between 1 and {count}."))),
            }
        }
        let table = builder::build(types.into_iter().flatten().collect())?;
        Ok(Self::new(table, base.version, games))
    }

    fn new(table: TypeTable, sdk_version: String, overlays: Vec<String>) -> Self {
        let mut by_class_name = HashMap::new();
        for ty in table.iter().filter(|t| t.kind() == TypeKind::Record) {
            by_class_name.entry(class_name(ty)).or_insert(ty.index());
        }
        let class_aliases = (CLASS_ALIASES.lines())
            .skip_while(|line| *line != format!("[{sdk_version}]"))
            .skip(1)
            .take_while(|line| !line.starts_with('['))
            .filter_map(|line| line.split_once('\t'))
            .filter_map(|(from, to)| Some((table.get(from)?.key(), table.get(to)?.key())))
            .collect();
        Self { table, sdk_version, overlays, by_class_name, class_aliases }
    }

    /// The version string, e.g. "20180100" or "hk_2014.1.0-r1".
    pub fn sdk_version(&self) -> &str {
        &self.sdk_version
    }

    /// The game of each overlay applied, in order.
    pub fn overlays(&self) -> &[String] {
        &self.overlays
    }

    pub fn table(&self) -> &TypeTable {
        &self.table
    }

    /// Finds a type by its identity, e.g. `hkArray<hkReal, hkContainerHeapAllocator>`.
    pub fn get(&self, identity: &str) -> Option<Type<'_>> {
        self.table.get(identity)
    }

    /// Finds a record by the flat name packfiles use: `hkRootLevelContainerNamedVariant` for
    /// `hkRootLevelContainer::NamedVariant`.
    pub fn get_class(&self, class_name: &str) -> Option<Type<'_>> {
        self.by_class_name.get(class_name).and_then(|&index| self.table.at(index as usize))
    }

    /// Whether the registry describes files with 4-byte pointers.
    pub fn is_32_bit(&self) -> bool {
        self.types().any(|t| &*t.name == "hkArray" && t.size == 12)
    }

    /// Every type once, in the order of their Ids.
    pub fn types(&self) -> impl Iterator<Item = Type<'_>> {
        self.table.iter()
    }

    /// The type an object that is pointed to is written as. This is the object's own type, except that the C# library
    /// can't tell some instantiations of a template apart and writes them all as the first one.
    pub(crate) fn object_type<'a>(&'a self, ty: Type<'a>) -> Type<'a> {
        let key = ty.key();
        ty.resolve(self.class_aliases.get(&key).copied().unwrap_or(key))
    }

    /// Whether an object of the class can be where the pointer is. Pointers to anything but a class take every object.
    pub(crate) fn can_point_to(&self, pointer: Type, class: Type) -> bool {
        let Some(expected) = pointer.inherited_sub_type().filter(|ty| ty.kind() == TypeKind::Record) else {
            return true;
        };
        let expected = self.object_type(expected);
        std::iter::successors(Some(class), |ty| ty.parent()).any(|ty| self.object_type(ty) == expected)
    }
}

/// The name a class has in a packfile.
pub(crate) fn class_name(ty: Type) -> String {
    ty.identity.replace("::", "")
}

#[derive(Default)]
struct Document {
    version: String,
    /// The optionals are as tagfiles store them, not as the runtime does.
    serialized_optionals: bool,
    /// The registry version an overlay is for.
    base: Option<String>,
    game: String,
    types: Vec<(u32, Entry)>,
}

struct Entry {
    data: TypeData,
    /// A type an overlay adds.
    new: bool,
}

fn apply_overlay(registry: &mut Document, overlay: Document) -> Result<()> {
    if let Some(base) = &overlay.base {
        if *base != registry.version {
            return Err(Error::invalid_data(format!(
                "Overlay is for registry {base}, but the base registry is {}.",
                registry.version
            )));
        }
    }

    let mut positions: HashMap<u32, usize> = registry.types.iter().enumerate().map(|(i, (id, _))| (*id, i)).collect();
    for (id, entry) in overlay.types {
        if entry.new {
            let next = registry.types.len() as u32 + 1;
            if id != next {
                return Err(Error::invalid_data(format!(
                    "New overlay type Id {id} must be {next}, the next Id after the base registry's."
                )));
            }
            positions.insert(id, registry.types.len());
            registry.types.push((id, entry));
            continue;
        }

        let replaced = (positions.get(&id).and_then(|&i| registry.types.get_mut(i)))
            .ok_or_else(|| Error::invalid_data(format!("Overlay type Id {id} is not in the base registry.")))?;
        if replaced.1.data.name != entry.data.name {
            return Err(Error::invalid_data(format!(
                "Overlay type Id {id} is \"{}\", but the base registry has \"{}\".",
                entry.data.name, replaced.1.data.name
            )));
        }
        replaced.1 = entry;
    }
    Ok(())
}

fn xml_error(error: impl std::fmt::Display) -> Error {
    Error::invalid_data(format!("The type registry isn't valid XML: {error}"))
}

fn parse(xml: &[u8]) -> Result<Document> {
    let xml = std::str::from_utf8(xml).map_err(xml_error)?;
    let mut reader = quick_xml::Reader::from_str(xml.trim_start_matches('\u{FEFF}'));
    let mut names = Names::default();
    let mut document = Document::default();
    loop {
        match reader.read_event().map_err(xml_error)? {
            Event::Start(element) | Event::Empty(element) => match element.name().as_ref() {
                b"HavokTypeRegistry" | b"HavokTypeRegistryOverlay" => {
                    let attributes = Attributes::of(&element)?;
                    document.version = attributes.find("Version").unwrap_or_default().to_owned();
                    document.base = attributes.find("Base").map(str::to_owned);
                    document.game = attributes.find("Game").unwrap_or_default().to_owned();
                    document.serialized_optionals = attributes.find("Optionals") == Some("Serialized");
                }
                b"HavokType" => {
                    let entry = parse_type(&Attributes::of(&element)?, &mut names)?;
                    document.types.push(entry);
                }
                name @ (b"Parameter" | b"Member" | b"Interface" | b"Preset") => {
                    let ty = (document.types.last_mut())
                        .ok_or_else(|| Error::invalid_data("The type registry has a member outside of a type."))?;
                    parse_child(name, &Attributes::of(&element)?, &mut ty.1.data, &mut names)?;
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }

    Ok(document)
}

/// Registries from a game's executable store the runtime's optionals; tagfiles serialize fewer bits. Runtime bit and
/// serialized bit.
const OPTIONAL_BITS_2018: [(u32, u32); 8] = [(0, 0), (1, 1), (4, 2), (23, 3), (24, 4), (26, 5), (17, 6), (28, 7)];

/// The 2019 runtime moved most of the bits down by 3.
const OPTIONAL_BITS_2019: [(u32, u32); 8] = [(0, 0), (1, 1), (4, 2), (20, 3), (21, 4), (23, 5), (14, 6), (25, 7)];

fn parse_type(attributes: &Attributes, names: &mut Names) -> Result<(u32, Entry)> {
    let reference = |name| -> Result<Option<u32>> { Ok(attributes.number::<u32>(name)?.checked_sub(1)) };
    let data = TypeData {
        name: names.intern(attributes.get("Name")?),
        size: attributes.number("Size")?,
        alignment: attributes.number("Alignment")?,
        format: attributes.number("Format")?,
        flags: attributes.number("Flags")?,
        optionals: attributes.number("Optionals")?,
        version: attributes.number("Version")?,
        hash: attributes.find("Hash").map(|_| attributes.number("Hash")).transpose()?,
        parent: reference("Parent")?,
        sub_type: reference("SubType")?,
        // Registries built from files only know how many properties a type has
        properties: match attributes.find("PropertyCount") {
            Some(_) => vec![None; attributes.number::<u16>("PropertyCount")?.into()],
            None => Vec::new(),
        },
        ..TypeData::default()
    };
    Ok((attributes.number("Id")?, Entry { data, new: attributes.find("New") == Some("true") }))
}

fn parse_child(element: &[u8], attributes: &Attributes, ty: &mut TypeData, names: &mut Names) -> Result<()> {
    let reference = |name| -> Result<u32> {
        let id: u32 = attributes.number(name)?;
        id.checked_sub(1).ok_or_else(|| Error::invalid_data(format!("The type {} refers to type 0.", ty.name)))
    };
    match element {
        b"Parameter" => {
            let value = match attributes.get("Kind")? {
                "Type" => TemplateValue::Type(reference("Value")?),
                "Value" => TemplateValue::Value(attributes.number("Value")?),
                kind => {
                    return Err(Error::invalid_data(format!("Invalid template parameter kind \"{kind}\" encountered.")))
                }
            };
            ty.template_parameters.push(TemplateParameter { name: names.intern(attributes.get("Name")?), value });
        }
        b"Member" => {
            let member = Member {
                name: names.intern(attributes.get("Name")?),
                flags: attributes.number("Flags")?,
                offset: attributes.number("Offset")?,
                ty: reference("Type")?,
            };
            if member.flags & member_flags::PROPERTY != 0 {
                ty.properties.push(Some(member));
            } else {
                ty.fields.push(member);
            }
        }
        b"Interface" => ty.interfaces.push(Interface { ty: reference("Type")?, offset: attributes.number("Offset")? }),
        _ => {
            // A few have none in the XML
            let value = attributes.find("Value").map_or(Ok(0), |_| attributes.number("Value"))?;
            ty.presets.push(Preset { name: names.intern(attributes.get("Name")?), value });
        }
    }
    Ok(())
}

/// Shares equal names: a registry repeats most of its member names many times.
#[derive(Default)]
struct Names(HashMap<String, Arc<str>>);

impl Names {
    fn intern(&mut self, name: &str) -> Arc<str> {
        if let Some(shared) = self.0.get(name) {
            return shared.clone();
        }
        let shared: Arc<str> = name.into();
        self.0.insert(name.to_owned(), shared.clone());
        shared
    }
}

struct Attributes<'a>(Vec<(&'a str, std::borrow::Cow<'a, str>)>);

impl<'a> Attributes<'a> {
    fn of(element: &'a BytesStart) -> Result<Self> {
        let mut attributes = Vec::with_capacity(12);
        for attribute in element.attributes() {
            let attribute = attribute.map_err(xml_error)?;
            let name = std::str::from_utf8(attribute.key.into_inner()).map_err(xml_error)?;
            attributes.push((name, attribute.normalized_value(XmlVersion::Implicit1_0).map_err(xml_error)?));
        }
        Ok(Self(attributes))
    }

    fn find(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(n, _)| *n == name).map(|(_, value)| &**value)
    }

    fn get(&self, name: &str) -> Result<&str> {
        self.find(name).ok_or_else(|| Error::invalid_data(format!("The type registry lacks a {name} attribute.")))
    }

    fn number<T: std::str::FromStr>(&self, name: &str) -> Result<T> {
        let text = self.get(name)?;
        text.parse().map_err(|_| {
            Error::invalid_data(format!("The type registry has \"{text}\" where {name} should be a number."))
        })
    }
}
