//! Makes objects out of random numbers, exactly as the Filler of tauri/parity's HavokFixtures does.

use sb_havok::reflection::{ArrayShape, Type, TypeKind, TypeRegistry};
use sb_havok::{Array, Items, ObjectGraph, ObjectId, Record, Value};
use sb_io::{Quaternion, Vector4};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub const PACKFILE_CHARACTERS: &str = "abcdefgXYZ_09 あ漢";
pub const TAGFILE_CHARACTERS: &str = "abcdefgXYZ_09 éÿ";

pub fn fnv(data: &[u8]) -> u64 {
    data.iter().fold(0xCBF29CE484222325, |hash, &b| (hash ^ u64::from(b)).wrapping_mul(0x100000001B3))
}

/// FNV-1a, folded to 32 bits.
pub fn hash(data: &[u8]) -> u32 {
    let hash = fnv(data);
    (hash ^ (hash >> 32)) as u32
}

pub struct Filler {
    registry: &'static TypeRegistry,
    characters: Vec<char>,
    /// The classes each type of pointer can point to.
    targets: HashMap<String, Vec<Type<'static>>>,
    state: u64,
    objects_left: u32,
    elements_left: usize,
    types: Vec<Type<'static>>,
    strings: Vec<Arc<str>>,
    graph: ObjectGraph,
}

impl Filler {
    pub fn new(
        registry: &'static TypeRegistry,
        characters: &str,
        unusable: &HashSet<String>,
        aliases: &HashSet<String>,
    ) -> Self {
        let mut targets: HashMap<String, Vec<Type>> = HashMap::new();
        for ty in registry.types().filter(|t| t.kind() == TypeKind::Record && t.hash.is_some()) {
            if unusable.contains(&*ty.identity) || aliases.contains(&*ty.identity) {
                continue;
            }
            let mut ancestor = Some(ty);
            while let Some(target) = ancestor {
                targets.entry(target.identity.to_string()).or_default().push(ty);
                ancestor = target.parent();
            }
        }
        Self {
            registry,
            characters: characters.chars().collect(),
            targets,
            state: 0,
            objects_left: 0,
            elements_left: 0,
            types: Vec::new(),
            strings: Vec::new(),
            graph: ObjectGraph::new(registry),
        }
    }

    pub fn registry(&self) -> &'static TypeRegistry {
        self.registry
    }

    pub fn create(&mut self, ty: Type<'static>, seed: u64) -> (ObjectGraph, ObjectId) {
        self.state = fnv(ty.identity.as_bytes()).wrapping_mul(seed) | 1;
        self.objects_left = 6;
        self.elements_left = 200;
        self.types.clear();
        self.strings.clear();
        self.graph = ObjectGraph::new(self.registry);
        let root = self.object(ty);
        (self.graph.clone(), root)
    }

    fn next(&mut self) -> u32 {
        self.state ^= self.state >> 12;
        self.state ^= self.state << 25;
        self.state ^= self.state >> 27;
        (self.state.wrapping_mul(0x2545F4914F6CDD1D) >> 32) as u32
    }

    fn below(&mut self, count: usize) -> usize {
        self.next() as usize % count
    }

    fn float(&mut self) -> f32 {
        ((self.next() % 255) as i32 - 127) as f32 * 0.5
    }

    fn vector(&mut self) -> Vector4 {
        Vector4::new(self.float(), self.float(), self.float(), self.float())
    }

    fn object(&mut self, ty: Type<'static>) -> ObjectId {
        // Added first, so that its fields can point back at it
        let id = self.graph.add(Record::new(ty).unwrap());
        self.types.push(ty);
        let record = self.record(ty);
        self.graph[id] = record;
        id
    }

    fn record(&mut self, ty: Type<'static>) -> Record {
        let mut record = Record::new(ty).unwrap();
        for field in ty.fields().iter().filter(|f| f.is_serialized()) {
            let value = self.value(ty.field_type(field));
            record.set(&field.name, value).unwrap();
        }
        record
    }

    fn value(&mut self, ty: Type<'static>) -> Value {
        match ty.kind() {
            TypeKind::Bool => (self.below(2) == 1).into(),
            TypeKind::Int => {
                let bits = u64::from(self.next()) << 32 | u64::from(self.next());
                let size = ty.int_storage().size() as u32 * 8;
                if ty.format & 0x200 != 0 {
                    ((bits << (64 - size)) as i64 >> (64 - size)).into()
                } else {
                    (bits << (64 - size) >> (64 - size)).into()
                }
            }
            TypeKind::Float => self.float().into(),
            TypeKind::String => match ty.fixed_string_length() {
                Some(length) => self.new_string(length, &"abcdefghijklmnop".chars().collect::<Vec<_>>()).into(),
                None => Value::String(self.string()),
            },
            TypeKind::Pointer => self.pointer(ty.sub_type()).into(),
            TypeKind::Record => self.record(ty).into(),
            TypeKind::Array => self.array(ty),
            kind => panic!("{ty} is {kind:?}"),
        }
    }

    fn new_string(&mut self, length: usize, characters: &[char]) -> Arc<str> {
        (0..length).map(|_| characters[self.below(16)]).collect::<String>().into()
    }

    fn string(&mut self) -> Option<Arc<str>> {
        match self.below(4) {
            0 => None,
            1 if self.strings.is_empty() => None,
            1 => {
                let index = self.below(self.strings.len());
                Some(self.strings[index].clone())
            }
            _ => {
                let length = self.below(10);
                let string = self.new_string(length, &self.characters.clone());
                self.strings.push(string.clone());
                Some(string)
            }
        }
    }

    fn pointer(&mut self, target: Option<Type<'static>>) -> Option<ObjectId> {
        let target = target?;
        let to_any = target.kind() == TypeKind::Void;
        if !to_any && target.kind() != TypeKind::Record {
            return None;
        }
        let targets = if to_any { None } else { self.targets.get(&*target.identity).cloned() }.unwrap_or_default();
        match self.below(4) {
            0 => None,
            1 => {
                let existing: Vec<usize> =
                    (0..self.types.len()).filter(|&i| to_any || targets.contains(&self.types[i])).collect();
                (!existing.is_empty()).then(|| ObjectId(existing[self.next() as usize % existing.len()] as u32))
            }
            _ if targets.is_empty() || self.objects_left == 0 => None,
            _ => {
                self.objects_left -= 1;
                let ty = targets[self.below(targets.len())];
                Some(self.object(ty))
            }
        }
    }

    fn array(&mut self, ty: Type<'static>) -> Value {
        let shape = ty.array_shape();
        let count = match shape {
            ArrayShape::Vector4 => return self.vector().into(),
            ArrayShape::Quaternion => {
                let Vector4 { x, y, z, w } = self.vector();
                return Quaternion::new(x, y, z, w).into();
            }
            ArrayShape::Matrix3 => return [self.vector(), self.vector(), self.vector()].into(),
            ArrayShape::Matrix4 => return [self.vector(), self.vector(), self.vector(), self.vector()].into(),
            ArrayShape::Any => {
                return match self.below(2) {
                    0 => Value::Pointer(None),
                    _ => ObjectId(self.below(self.types.len()) as u32).into(),
                }
            }
            ArrayShape::Fixed(count) if &*ty.name == "T[N]" => count,
            ArrayShape::Fixed(_) | ArrayShape::PropertyBag | ArrayShape::Unsupported => return Value::default_of(ty),
            _ => {
                let count = self.below(4).min(self.elements_left);
                self.elements_left -= count;
                count
            }
        };
        let element = ty.inherited_sub_type().unwrap();
        let values: Vec<Value> = (0..count).map(|_| self.value(element)).collect();
        Value::Array(Box::new(Array::new(pack(element, values))))
    }
}

/// Elements in the form their type has in an array.
fn pack(element: Type<'static>, values: Vec<Value>) -> Items {
    let mut items = Items::empty(element);
    for value in values {
        match (&mut items, value) {
            (Items::Bool(v), Value::Bool(x)) => v.push(x),
            (Items::I8(v), Value::Int(x)) => v.push(x.try_into().unwrap()),
            (Items::I16(v), Value::Int(x)) => v.push(x.try_into().unwrap()),
            (Items::I32(v), Value::Int(x)) => v.push(x.try_into().unwrap()),
            (Items::I64(v), Value::Int(x)) => v.push(x),
            (Items::U8(v), Value::UInt(x)) => v.push(x.try_into().unwrap()),
            (Items::U16(v), Value::UInt(x)) => v.push(x.try_into().unwrap()),
            (Items::U32(v), Value::UInt(x)) => v.push(x.try_into().unwrap()),
            (Items::U64(v), Value::UInt(x)) => v.push(x),
            (Items::F32(v), Value::Float(x)) => v.push(x),
            (Items::Vector4(v), Value::Vector4(x)) => v.push(x),
            (Items::Records(v), Value::Record(x)) => v.push(*x),
            (Items::Values(v), x) => v.push(x),
            (_, x) => panic!("{element} can't be {x:?}"),
        }
    }
    items
}
