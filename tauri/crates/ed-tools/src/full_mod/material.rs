//! MATBINs merge by parameter name and sampler type. Retain duplicate names
//! by occurrence. Numeric vectors are decided one component at a time.
use std::{collections::HashMap, fmt::Display, str::FromStr};

use ed_param::merge::Resolution;
use sb_assets::matbin::{Matbin, ParamValue};
use sb_containers::{read_file_with, write_file, ReadOptions};
use sb_contract::{AppError, Result};

use super::choices::{Kind, Manual, Problem, Recorder};

struct Fields<'a> {
    path: &'a str,
    source: &'a str,
    choices: &'a mut Recorder,
}

impl Fields<'_> {
    fn field<T: Display + FromStr + PartialEq + Clone>(
        &mut self,
        name: &str,
        kind: Manual,
        existing: &mut T,
        incoming: &T,
    ) -> Result<()> {
        if existing == incoming || (kind == Manual::Float && existing.to_string() == incoming.to_string()) {
            return Ok(());
        }
        let resolution = self.choices.decide(Problem {
            inputs: None,
            kind: Kind::Material,
            path: format!("{} :: MATBIN/{name}", self.path),
            source: self.source.to_owned(),
            reason: "Different material values".into(),
            existing: existing.to_string(),
            incoming: incoming.to_string(),
            manual: Some(kind),
        });
        match resolution {
            Resolution::UseLater => existing.clone_from(incoming),
            Resolution::Manual { value } => {
                let value = match kind {
                    Manual::Text => value,
                    Manual::Bool => value.trim().to_ascii_lowercase(),
                    _ => value.trim().to_owned(),
                };
                *existing = value.parse().map_err(|_| AppError::invalid(format!("Invalid value for {name}")))?;
            }
            _ => {}
        }
        Ok(())
    }

    fn floats(&mut self, name: &str, old: &mut [f32], new: &[f32]) -> Result<()> {
        for (i, (a, b)) in old.iter_mut().zip(new).enumerate() {
            self.field(&format!("{name}[{i}]"), Manual::Float, a, b)?;
        }
        Ok(())
    }

    fn value(&mut self, name: &str, a: &mut ParamValue, b: &ParamValue) -> Result<bool> {
        use ParamValue::*;
        match (a, b) {
            (Int(x), Int(y)) => self.field(name, Manual::Int, x, y)?,
            (Int2(x), Int2(y)) => {
                for (i, (a, b)) in x.iter_mut().zip(y).enumerate() {
                    self.field(&format!("{name}[{i}]"), Manual::Int, a, b)?;
                }
            }
            (Bool(x), Bool(y)) => self.field(name, Manual::Bool, x, y)?,
            (Float(x), Float(y)) => self.field(name, Manual::Float, x, y)?,
            (Float2(x), Float2(y)) => self.floats(name, x, y)?,
            (Float3(x), Float3(y)) => self.floats(name, x, y)?,
            (Float4(x), Float4(y)) => self.floats(name, x, y)?,
            (Float5(x), Float5(y)) => self.floats(name, x, y)?,
            (x, y) => {
                if self.choices.later(Problem {
                    inputs: None,
                    kind: Kind::Material,
                    path: format!("{} :: MATBIN/{name}/Type", self.path),
                    source: self.source.to_owned(),
                    reason: "Taking the incoming type also replaces the value and key".into(),
                    existing: format!("{x:?}"),
                    incoming: format!("{y:?}"),
                    manual: None,
                }) {
                    x.clone_from(y);
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

fn slots<'a>(names: impl Iterator<Item = &'a str> + 'a) -> impl Iterator<Item = (String, usize)> + 'a {
    let mut seen = HashMap::new();
    names.map(move |name| {
        let ordinal = seen.entry(name).or_insert(0);
        *ordinal += 1;
        (name.to_owned(), *ordinal)
    })
}

fn display((name, ordinal): &(String, usize)) -> String {
    if *ordinal == 1 {
        name.clone()
    } else {
        format!("{name} #{ordinal}")
    }
}

pub(super) fn merge(
    path: &str,
    source: &str,
    choices: &mut Recorder,
    first: &[u8],
    second: &[u8],
    options: &ReadOptions,
) -> Result<Vec<u8>> {
    let (mut a, compression) = read_file_with::<Matbin>(first, options)?;
    let (b, _) = read_file_with::<Matbin>(second, options)?;
    let mut fields = Fields { path, source, choices };
    fields.field("ShaderPath", Manual::Text, &mut a.shader_path, &b.shader_path)?;
    fields.field("SourcePath", Manual::Text, &mut a.source_path, &b.source_path)?;
    fields.field("Key", Manual::UInt, &mut a.key, &b.key)?;
    let params: HashMap<_, _> = slots(a.params.iter().map(|p| p.name.as_str())).zip(0usize..).collect();
    for (slot, new) in slots(b.params.iter().map(|p| p.name.as_str())).zip(&b.params) {
        if let Some(&index) = params.get(&slot) {
            let old = &mut a.params[index];
            let name = format!("Param/{}", display(&slot));
            fields.field(&format!("{name}/Key"), Manual::UInt, &mut old.key, &new.key)?;
            if fields.value(&name, &mut old.value, &new.value)? {
                old.key = new.key;
            }
        } else {
            a.params.push(new.clone())
        }
    }
    let samplers: HashMap<_, _> = slots(a.samplers.iter().map(|s| s.r#type.as_str())).zip(0usize..).collect();
    for (slot, new) in slots(b.samplers.iter().map(|s| s.r#type.as_str())).zip(&b.samplers) {
        if let Some(&index) = samplers.get(&slot) {
            let old = &mut a.samplers[index];
            let name = format!("Sampler/{}", display(&slot));
            fields.field(&format!("{name}/Path"), Manual::Text, &mut old.path, &new.path)?;
            fields.field(&format!("{name}/Key"), Manual::UInt, &mut old.key, &new.key)?;
            fields.field(&format!("{name}/Unk14[0]"), Manual::Float, &mut old.unk14.x, &new.unk14.x)?;
            fields.field(&format!("{name}/Unk14[1]"), Manual::Float, &mut old.unk14.y, &new.unk14.y)?;
        } else {
            a.samplers.push(new.clone())
        }
    }
    Ok(write_file(&a, compression)?)
}
