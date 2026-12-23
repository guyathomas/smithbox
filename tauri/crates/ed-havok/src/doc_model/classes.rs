use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use parking_lot::RwLock;
use sb_havok::reflection::{ArrayShape, Type, TypeKind};

/// The C# names of classes: the namespaces, then the classes whose name doesn't follow from that in the registry, mostly
/// templates. Written by tauri/parity-app (HavokDocModel).
const CLASS_NAMES: &str = include_str!("class_names.txt");

/// Fields that Demon's Souls' files of Havok 5.1 have and those of 5.5 don't. C# puts them behind the others of their class.
const ONLY_IN_5_1: [&str; 2] = ["numberOfTracks", "animationTrackToBoneIndices"];

/// What the C# app calls the class of an object, and the order in which it goes through the fields. The names are those
/// that users know, and that the descriptions, bookmarks and templates are written with.
///
/// Fields are given by their index in [`Type::fields`]. Those that no file has are left out.
#[derive(Debug)]
pub struct Class {
    pub ty: Type<'static>,
    /// `StateInfo` for `hkbStateMachine::StateInfo`.
    pub name: Box<str>,
    /// With the class it is in: `hkbStateMachine+StateInfo`. A namespace ends in a dot: ``hk.ValueAttribute`1``.
    pub full_name: Box<str>,
    /// In the order that lists, searches and trees go through them (`HavokPropertyCache.cs`): each class of the hierarchy
    /// after those that come first in the alphabet. Classes in other classes come last.
    pub fields: Box<[usize]>,
    /// The fields of the class itself, then those that it inherits. Edits go through them in this order.
    pub declared: Box<[usize]>,
    /// Those of `fields` that can hold objects or records.
    pub(super) links: Box<[Link]>,
    /// Those of `declared`.
    pub(super) declared_links: Box<[Link]>,
}

/// A field that can hold objects or records, itself or as a list.
#[derive(Debug, Clone, Copy)]
pub(super) struct Link {
    /// Its index in [`Type::fields`].
    pub field: u16,
    /// Its index in [`Record::fields`](sb_havok::Record::fields).
    pub position: u16,
}

impl Class {
    /// Whether it is the class with this name, or inherits from it. The name is that in the registry, `hkbStateMachine::StateInfo`.
    pub fn is_a(&self, identity: &str) -> bool {
        self.ty.is_a(identity)
    }

    /// The name of a field as C# and the descriptions have it: `m_stateId`.
    pub fn field_name(&self, field: usize) -> String {
        format!("m_{}", self.ty.fields()[field].name)
    }
}

/// The class of a type of a registry.
pub fn class_of(ty: Type<'static>) -> &'static Class {
    static CLASSES: LazyLock<RwLock<HashMap<usize, &'static Class>>> = LazyLock::new(RwLock::default);
    // The registries are never dropped, so an address is always the same type
    let key = std::ptr::from_ref(ty.data()) as usize;
    if let Some(class) = CLASSES.read().get(&key) {
        return class;
    }
    let class = Box::new(make(ty));
    CLASSES.write().entry(key).or_insert_with(|| Box::leak(class))
}

fn make(ty: Type<'static>) -> Class {
    let full_name = full_name(ty);
    let name = full_name.rsplit(['+', '.']).next().unwrap_or_default().into();
    // The most derived class first
    let classes: Vec<_> = std::iter::successors(Some(ty), |ty| ty.parent()).collect();
    let own = |level: usize| {
        let inherited = classes.get(level + 1).map_or(0, |parent| parent.fields().len());
        let own = inherited..classes[level].fields().len();
        // One that the class has again hides the inherited one
        let mut own: Vec<_> = own
            .filter(|index| {
                let name = &ty.fields()[*index].name;
                ty.fields()[*index].is_serialized() && ty.field_index(name) == Some(*index)
            })
            .collect();
        own.sort_by_key(|index| ONLY_IN_5_1.contains(&&*ty.fields()[*index].name));
        own
    };
    let mut order: Vec<_> = (0..classes.len()).map(|level| (SourceOrder::of(classes[level]), level)).collect();
    let declared: Box<[_]> = order.iter().flat_map(|(_, level)| own(*level)).collect();
    order.sort();
    let fields: Box<[_]> = order.iter().flat_map(|(_, level)| own(*level)).collect();
    let (links, declared_links) = (links_of(ty, &fields), links_of(ty, &declared));
    Class { ty, name, full_name: full_name.into(), fields, declared, links, declared_links }
}

fn links_of(ty: Type, fields: &[usize]) -> Box<[Link]> {
    let holds = |field: &usize| can_hold(ty.field_type(&ty.fields()[*field]));
    let position = |field: usize| ty.fields()[..field].iter().filter(|field| field.is_serialized()).count();
    let link = |field: &usize| Link { field: *field as u16, position: position(*field) as u16 };
    fields.iter().filter(|field| holds(field)).map(link).collect()
}

/// Whether a value of a type can be an object, a record or a list of them.
fn can_hold(ty: Type) -> bool {
    match ty.kind() {
        TypeKind::Record | TypeKind::Pointer => true,
        TypeKind::Array => match ty.array_shape() {
            ArrayShape::Any => true,
            ArrayShape::Vector4 | ArrayShape::Quaternion | ArrayShape::Matrix3 | ArrayShape::Matrix4 => false,
            _ => ty.inherited_sub_type().is_some_and(can_hold),
        },
        _ => false,
    }
}

/// Where the compiler puts a class: those that aren't in another class first, by namespace and then by the name of their file.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct SourceOrder {
    depth: usize,
    /// It takes the last of several namespaces first, but none before the one it is in.
    namespace: Vec<Reverse<String>>,
    file: String,
    /// In one file they are in the order of the registry, which has all types in one list.
    address: usize,
}

impl SourceOrder {
    fn of(ty: Type) -> Self {
        let name = full_name(ty);
        let (outer, inner) = (name.split('+').next().unwrap_or_default(), name.matches('+').count());
        let path = outer.split('`').next().unwrap_or_default().to_ascii_uppercase();
        let mut path: Vec<_> = path.split('.').map(|part| Reverse(part.to_owned())).collect();
        let file = path.pop().unwrap_or_default().0;
        Self { depth: inner, namespace: path, file, address: std::ptr::from_ref(ty.data()) as usize }
    }
}

fn full_name(ty: Type) -> String {
    static NAMES: LazyLock<(HashSet<&str>, HashMap<&str, &str>)> = LazyLock::new(|| {
        let (names, namespaces): (Vec<_>, Vec<_>) = CLASS_NAMES.lines().partition(|line| line.contains('\t'));
        (namespaces.into_iter().collect(), names.iter().filter_map(|line| line.split_once('\t')).collect())
    });
    let (namespaces, names) = &*NAMES;
    let identity = &*ty.identity;
    if let Some(name) = names.get(identity) {
        return (*name).to_owned();
    }
    let ends = identity.match_indices("::").map(|(at, _)| at).filter(|at| namespaces.contains(&identity[..*at]));
    let Some(end) = ends.last() else { return identity.replace("::", "+") };
    format!("{}.{}", identity[..end].replace("::", "."), identity[end + 2..].replace("::", "+"))
}
