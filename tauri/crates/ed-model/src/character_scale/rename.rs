//! Names embedded in a copy. Never rename skeleton or bone strings. Models
//! and track bindings must both continue to refer to the very same names.
use sb_contract::{AppError, Result};
use sb_havok::{Items, ObjectGraph, ObjectId, Record, Value};
use sb_resources::animation_data::SkeletonData;
use sb_scripts::tae::Tae;

pub fn number(id: &str) -> Result<i32> {
    if id.len() == 5 && id.starts_with('c') && id[1..].bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(n) = id[1..].parse() {
            return Ok(n);
        }
    }
    Err(AppError::invalid("Enter a character ID with c and four digits."))
}

#[derive(Debug, Clone)]
pub struct Rename {
    pub from: String,
    pub to: String,
    source: i32,
    target: i32,
}
impl Rename {
    pub fn new(from: &str, to: &str) -> Result<Self> {
        let (source, target) = (number(from)?, number(to)?);
        Ok(Self { from: from.into(), to: to.into(), source, target })
    }
    pub fn text(&self, input: &str) -> String {
        input.replace(&self.from, &self.to).replace(&self.from.to_ascii_uppercase(), &self.to)
    }
    pub fn same_bones(&self, a: &SkeletonData, b: &SkeletonData) -> bool {
        let plain = |s: &str| s.to_ascii_lowercase().replace(&self.from, "cXXXX").replace(&self.to, "cXXXX");
        a.bones.len() == b.bones.len()
            && a.bones.iter().zip(&b.bones).all(|(a, b)| a.parent == b.parent && plain(&a.name) == plain(&b.name))
    }
    pub fn time_act(&self, tae: &mut Tae) -> Result<()> {
        if tae.id % 10_000 == self.source {
            tae.id = tae
                .id
                .checked_add(self.target - self.source)
                .ok_or_else(|| AppError::invalid("Time Act ID is too large to move."))?;
        }
        for name in [&mut tae.skeleton_name, &mut tae.sib_name].into_iter().flatten() {
            *name = self.text(name);
        }
        Ok(())
    }
    pub fn graph(&self, objects: &mut ObjectGraph) -> usize {
        (0..objects.len()).filter_map(|i| objects.get_mut(ObjectId(i as u32)).map(|r| self.record(r))).sum()
    }
    fn record(&self, r: &mut Record) -> usize {
        if matches!(&*r.ty().identity, "hkaBone" | "hkaSkeleton") {
            return 0;
        }
        let keys = r.fields().map(|(k, _)| k).collect::<Vec<_>>();
        keys.into_iter().filter_map(|k| r.get_mut(k).map(|v| self.value(v))).sum()
    }
    fn value(&self, v: &mut Value) -> usize {
        match v {
            Value::String(Some(s)) => {
                let renamed = self.text(s);
                if renamed == **s {
                    return 0;
                }
                *s = renamed.into();
                1
            }
            Value::Record(r) => self.record(r),
            Value::Array(a) => self.items(&mut a.items),
            Value::PointedValues(items) => self.items(items),
            _ => 0,
        }
    }
    fn items(&self, items: &mut Items) -> usize {
        match items {
            Items::Records(records) => records.iter_mut().map(|r| self.record(r)).sum(),
            Items::Values(values) => values.iter_mut().map(|v| self.value(v)).sum(),
            _ => 0,
        }
    }

    pub fn sound(&self, path: &str, data: &mut [u8]) {
        let path = path.to_ascii_lowercase();
        if path.ends_with(".bnk") && data.len() >= 16 && data.starts_with(b"BKHD") {
            let hash = format!("cs_{}", self.to)
                .bytes()
                .fold(2_166_136_261u32, |h, b| h.wrapping_mul(16_777_619) ^ u32::from(b));
            data[12..16].copy_from_slice(&hash.to_le_bytes());
        } else if path.ends_with(".fev") || path.ends_with(".itl") {
            let a = format!("sprj_{}", self.from);
            let b = format!("sprj_{}", self.to);
            replace(data, a.as_bytes(), b.as_bytes());
            replace(data, a.to_ascii_uppercase().as_bytes(), b.to_ascii_uppercase().as_bytes());
        }
    }
}

fn replace(data: &mut [u8], from: &[u8], to: &[u8]) {
    let Some(end) = data.len().checked_sub(from.len()) else { return };
    for start in 0..=end {
        let section = &mut data[start..start + from.len()];
        if section == from {
            section.copy_from_slice(to);
        }
    }
}
