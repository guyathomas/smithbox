//! Apply the same dimensional rules in each Havok SDK. Only a class and
//! field named by a rule is scaled. Vectors can also carry a direction,
//! a rotation angle, padding or a radius in W.
pub mod cloth;
mod rules;
use sb_havok::{Items, ObjectGraph, ObjectId, Record, Value};
use sb_hkgeom::builders::mass::pack_vector3;
use sb_io::{Vector3, Vector4};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Skeleton,
    Physics { scale_mass: bool },
    Cloth,
    Behavior,
    Clip,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Length,
    Xyz,
    Xyzw,
    W,
    Translation,
    Obb,
    Row4,
    Packed,
}

struct Rule {
    class: &'static str,
    path: &'static str,
    op: Op,
    power: i32,
    fixed: i32,
}

impl Rule {
    const fn new(class: &'static str, path: &'static str, op: Op, power: i32, fixed: i32) -> Self {
        Self { class, path, op, power, fixed }
    }
}

impl Group {
    fn rules(self) -> &'static [Rule] {
        match self {
            Self::Skeleton => rules::SKELETON,
            Self::Physics { .. } => rules::PHYSICS,
            Self::Cloth => rules::CLOTH,
            Self::Behavior => rules::BEHAVIOR,
            Self::Clip => rules::CLIP,
        }
    }
    fn power(self, rule: &Rule) -> i32 {
        if self == (Self::Physics { scale_mass: false }) {
            rule.fixed
        } else {
            rule.power
        }
    }
    pub fn apply(self, graph: &mut ObjectGraph, scale: f32) -> usize {
        let mut changed = 0;
        for i in 0..graph.len() {
            let Some(record) = graph.get_mut(ObjectId(i as u32)) else { continue };
            let ty = record.ty();
            for rule in self.rules().iter().filter(|r| r.class == &*ty.identity) {
                let power = self.power(rule);
                if power != 0 {
                    changed += apply(record, rule.path, rule.op, scale.powf(power as f32));
                }
            }
            if self == Self::Cloth {
                changed += cloth::operator(record, scale);
            }
        }
        changed
    }
}

/// Games use very large sentinels for unset values.
pub fn mul(value: f32, factor: f32) -> f32 {
    if value.abs() < 1e30 {
        value * factor
    } else {
        value
    }
}
pub fn xyz(v: Vector3, f: f32) -> Vector3 {
    Vector3::new(mul(v.x, f), mul(v.y, f), mul(v.z, f))
}

fn vector(v: &mut Vector4, op: Op, f: f32) -> usize {
    if matches!(op, Op::Xyz | Op::Xyzw) {
        v.x = mul(v.x, f);
        v.y = mul(v.y, f);
        v.z = mul(v.z, f);
    } else if op != Op::W {
        return 0;
    }
    if matches!(op, Op::W | Op::Xyzw) {
        v.w = mul(v.w, f);
    }
    1
}

fn packed(items: &mut Items, f: Vector3) -> usize {
    let Items::I16(values) = items else { return 0 };
    let Ok(values) = <&mut [i16; 4]>::try_from(values.as_mut_slice()) else { return 0 };
    let step = f32::from_bits(u32::from(values[3] as u16) << 16) * 65536.;
    let original = Vector3::new(f32::from(values[0]), f32::from(values[1]), f32::from(values[2])) * step;
    pack_vector3(values, original * f);
    1
}

fn packed_record(record: &mut Record, f: Vector3) -> usize {
    match record.get_mut("values") {
        Some(Value::Array(a)) => packed(&mut a.items, f),
        _ => 0,
    }
}

fn scalar(value: &mut Value, op: Op, f: f32) -> usize {
    match value {
        Value::Float(v) if op == Op::Length => {
            *v = mul(*v, f);
            1
        }
        Value::Vector4(v) => vector(v, op, f),
        Value::Matrix4(rows) if matches!(op, Op::Translation | Op::Obb | Op::Row4) => {
            vector(&mut rows[3], if op == Op::Row4 { Op::Xyzw } else { Op::Xyz }, f);
            if op == Op::Obb {
                for row in &mut rows[..3] {
                    row.w = mul(row.w, f);
                }
            }
            1
        }
        Value::Record(r) if op == Op::Packed => packed_record(r, Vector3::splat(f)),
        Value::Array(a) if op == Op::Packed => packed(&mut a.items, Vector3::splat(f)),
        _ => 0,
    }
}

fn list(items: &mut Items, rest: Option<&str>, op: Op, f: f32) -> usize {
    match items {
        Items::F32(t) if rest.is_none() && op == Op::Length => {
            for v in &mut *t {
                *v = mul(*v, f);
            }
            t.len()
        }
        Items::Vector4(t) if rest.is_none() => t.iter_mut().map(|v| vector(v, op, f)).sum(),
        Items::Records(t) => t
            .iter_mut()
            .map(|r| match rest {
                Some(path) => apply(r, path, op, f),
                None if op == Op::Packed => packed_record(r, Vector3::splat(f)),
                None => 0,
            })
            .sum(),
        Items::Values(t) => t.iter_mut().map(|v| nested(v, rest, op, f)).sum(),
        _ => 0,
    }
}
fn nested(value: &mut Value, rest: Option<&str>, op: Op, f: f32) -> usize {
    match rest {
        None => scalar(value, op, f),
        Some(path) => {
            if let Value::Record(r) = value {
                apply(r, path, op, f)
            } else {
                0
            }
        }
    }
}

fn apply(record: &mut Record, path: &str, op: Op, f: f32) -> usize {
    let (first, rest) = path.split_once('.').map_or((path, None), |(a, b)| (a, Some(b)));
    if let Some(field) = first.strip_suffix("[]") {
        match record.get_mut(field) {
            Some(Value::Array(a)) => list(&mut a.items, rest, op, f),
            _ => 0,
        }
    } else {
        record.get_mut(first).map_or(0, |value| nested(value, rest, op, f))
    }
}

#[cfg(test)]
#[test]
fn all_rules_follow_the_linked_game_tables() {
    let tables: std::collections::BTreeMap<String, Vec<String>> =
        serde_json::from_str(include_str!("../../../tests/fixtures/character-scale/rules.json")).unwrap();
    for (name, group) in [
        ("Skeleton", Group::Skeleton),
        ("Physics", Group::Physics { scale_mass: true }),
        ("FixedMass", Group::Physics { scale_mass: false }),
        ("Cloth", Group::Cloth),
        ("Behavior", Group::Behavior),
        ("Clip", Group::Clip),
    ] {
        let actual = group
            .rules()
            .iter()
            .map(|r| format!("{} {} {:?} {}", r.class, r.path, r.op, group.power(r)))
            .collect::<Vec<_>>();
        assert_eq!(actual, tables[name]);
    }
}
