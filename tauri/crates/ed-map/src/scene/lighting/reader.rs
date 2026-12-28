//! GPARAMs in priority order. A field falls through independently of its neighbours.
//! Numeric row IDs select a light set, fog volume or bank. Repeated IDs are time keys.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use sb_io::{Vector2, Vector3, Vector4};
use sb_scripts::gparam::{Field, FieldValue, FieldValues, Gparam, Param};

#[derive(Clone)]
pub(super) struct Entry {
    pub name: String,
    pub file: Arc<Gparam>,
}

pub(super) struct Reader<'a> {
    pub chain: &'a [Entry],
    pub hours: f32,
    pub sources: BTreeMap<String, String>,
    pub fields: BTreeSet<(String, String)>,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Value<'a> {
    Float(f32),
    Scalar(f64),
    Text(&'a str),
    Pair(Vector2),
    Triple(Vector3),
    Color(Vector4),
}

impl Value<'_> {
    fn number(self) -> Option<f64> {
        match self {
            Self::Float(n) => Some(n.into()),
            Self::Scalar(n) => Some(n),
            Self::Text(s) => s.trim().parse().ok(),
            _ => None,
        }
    }

    fn blend(self, next: Self, t: f32, angle: bool) -> Self {
        match (self, next) {
            (Self::Float(a), Self::Float(b)) => Self::Float(a + (b - a) * t),
            (Self::Pair(a), Self::Pair(b)) if angle => {
                // Only yaw wraps. Pitch passes through zero as the sun crosses the horizon.
                let delta = b.y - a.y;
                let tau = std::f32::consts::TAU;
                let yaw = delta - (delta / tau).round_ties_even() * tau;
                Self::Pair(Vector2::new(a.x + (b.x - a.x) * t, a.y + yaw * t))
            }
            (Self::Pair(a), Self::Pair(b)) => Self::Pair(a.lerp(b, t)),
            (Self::Triple(a), Self::Triple(b)) => Self::Triple(a.lerp(b, t)),
            (Self::Color(a), Self::Color(b)) => Self::Color(a.lerp(b, t)),
            _ => self,
        }
    }
}

pub(super) trait Convert: Copy {
    fn read(value: Value<'_>) -> Option<Self>;
}

macro_rules! vector {
    ($ty:ty,$variant:ident) => {
        impl Convert for $ty {
            fn read(value: Value<'_>) -> Option<Self> {
                if let Value::$variant(v) = value {
                    Some(v)
                } else {
                    None
                }
            }
        }
    };
}
vector!(Vector2, Pair);
vector!(Vector3, Triple);
vector!(Vector4, Color);

impl Convert for f32 {
    fn read(value: Value<'_>) -> Option<Self> {
        Some(value.number()? as f32)
    }
}
impl Convert for bool {
    fn read(value: Value<'_>) -> Option<Self> {
        Some(value.number()? != 0.0)
    }
}
macro_rules! integer {
    ($ty:ty) => {
        impl Convert for $ty {
            fn read(value: Value<'_>) -> Option<Self> {
                if let Value::Text(text) = value {
                    return text.trim().parse().ok();
                }
                let n = value.number()?.round_ties_even();
                (n >= Self::MIN as f64 && n <= Self::MAX as f64).then_some(n as Self)
            }
        }
    };
}
integer!(i32);
integer!(u32);

#[derive(Clone, Copy)]
struct Keys<'a> {
    previous: Value<'a>,
    next: Value<'a>,
    t: f32,
}

impl Keys<'_> {
    fn get<T: Convert>(self, angle: bool) -> Option<T> {
        let value = if self.t == 0.0 { self.previous } else { self.previous.blend(self.next, self.t, angle) };
        T::read(value)
    }
}

fn neighbours<'a, T>(
    values: &'a [FieldValue<T>],
    id: i32,
    hours: f32,
    convert: impl Fn(&'a T) -> Value<'a>,
) -> Option<Keys<'a>> {
    let wrap = |v: f32| (v % 24.0 + 24.0) % 24.0;
    let hours = wrap(hours);
    // Stable for rows sharing a timestamp: the last one at or before the hour, the first one after.
    let mut rows: Vec<_> = values.iter().filter(|row| row.id == id).collect();
    rows.sort_by(|a, b| a.time_of_day.total_cmp(&b.time_of_day));
    let i = rows.partition_point(|key| key.time_of_day <= hours);
    let previous = if i == 0 { *rows.last()? } else { rows[i - 1] };
    let next = if i == rows.len() { rows[0] } else { rows[i] };
    let span = wrap(next.time_of_day - previous.time_of_day);
    let t = if span > 0.0 { wrap(hours - previous.time_of_day) / span } else { 0.0 };
    let previous = convert(&previous.value);
    let next = if span > 0.0 { convert(&next.value) } else { previous };
    Some(Keys { previous, next, t })
}

fn keys(field: &Field, id: i32, hours: f32) -> Option<Keys<'_>> {
    use FieldValues::*;
    macro_rules! number {
        ($values:expr) => {
            neighbours($values, id, hours, |v| Value::Scalar(*v as f64))
        };
    }
    match &field.values {
        Float(v) => neighbours(v, id, hours, |n| Value::Float(*n)),
        Vec2(v) => neighbours(v, id, hours, |n| Value::Pair(*n)),
        Vec3(v) => neighbours(v, id, hours, |n| Value::Triple(*n)),
        Vec4(v) => neighbours(v, id, hours, |n| Value::Color(*n)),
        Color(v) => neighbours(v, id, hours, |c| {
            Value::Color(Vector4::new(c.r as f32, c.g as f32, c.b as f32, c.a as f32) / 255.0)
        }),
        String(v) => neighbours(v, id, hours, |s| Value::Text(s)),
        Bool(v) => neighbours(v, id, hours, |b| Value::Scalar(u8::from(*b) as f64)),
        Sbyte(v) => number!(v),
        Short(v) => number!(v),
        Int(v) => number!(v),
        Long(v) => number!(v),
        Byte(v) => number!(v),
        Ushort(v) => number!(v),
        Uint(v) => number!(v),
        Ulong(v) => number!(v),
        Double(v) => number!(v),
    }
}

pub(super) fn has_row(group: &Param, id: i32) -> bool {
    group.fields.iter().any(|f| keys(f, id, 0.0).is_some())
}

pub(super) fn exact<T: Convert>(group: &Param, key: &str, id: i32, hours: f32, angle: bool) -> Option<T> {
    let field = group.fields.iter().find(|f| f.key == key)?;
    keys(field, id, hours)?.get(angle)
}

impl<'a> Reader<'a> {
    pub fn new(chain: &'a [Entry], hours: f32) -> Self {
        Self { chain, hours, sources: BTreeMap::new(), fields: BTreeSet::new() }
    }

    fn find<T>(&mut self, group: &str, key: &str, id: i32, convert: impl Fn(Keys<'_>) -> Option<T>) -> Option<T> {
        self.fields.insert((group.to_string(), key.to_string()));
        for entry in self.chain {
            let field = entry
                .file
                .params
                .iter()
                .find(|p| p.key == group)
                .and_then(|param| param.fields.iter().find(|f| f.key == key));
            let Some(field) = field else { continue };
            let mut used = id;
            let mut pair = keys(field, id, self.hours);
            if pair.is_none() && id != 0 {
                used = 0;
                pair = keys(field, 0, self.hours);
            }
            if let Some(value) = pair.and_then(&convert) {
                self.sources.insert(key.into(), format!("{} #{used}", entry.name));
                return Some(value);
            }
        }
        None
    }

    pub fn get<T: Convert>(&mut self, group: &str, key: &str, id: i32, default: T) -> T {
        self.find(group, key, id, |k| k.get(false)).unwrap_or(default)
    }

    pub fn angle(&mut self, group: &str, key: &str, id: i32, default: Vector2) -> Vector2 {
        self.find(group, key, id, |k| k.get(true)).unwrap_or(default)
    }

    pub fn pair<T: Convert>(&mut self, group: &str, key: &str, id: i32, default: T) -> (T, T, f32) {
        self.find(group, key, id, |k| Some((T::read(k.previous)?, T::read(k.next)?, k.t)))
            .unwrap_or((default, default, 0.0))
    }
}
