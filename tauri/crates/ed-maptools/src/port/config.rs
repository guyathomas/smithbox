//! The material rule table, ranked sampler roles and hit-filter mappings used by map ports.
use super::layout::{Donor, Model};
use fancy_regex::Regex;
use sb_assets::matbin::{Param, ParamValue};
use sb_contract::{AppError, Result};
use serde::{Deserialize, Deserializer};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Config {
    pub copied_params: Vec<String>,
    pub suffixes: BTreeMap<String, String>,
    pub metallic_threshold: f32,
    pub metallic_coverage: f32,
    pub metallic_ramp: [f32; 2],
    pub aet_group_from: i32,
    pub default_shader: String,
    #[serde(default)]
    pub texture_suffixes: Vec<String>,
    pub rules: Vec<Rule>,
    pub model: Model,
    pub shaders: BTreeMap<String, Shader>,
}
impl Config {
    pub fn rule(&self, name: &str, metallic: bool) -> Option<&Rule> {
        let mtd = MtdName::new(name);
        self.rules.iter().find(|r| r.matches(&mtd, metallic))
    }
    pub fn graph_rule(&self, name: &str, base: &str, tokens: BTreeSet<String>, metallic: bool) -> Option<&Rule> {
        let graph = MtdName { name, base, blend: 0, tokens };
        self.rules.iter().find(|r| r.matches(&graph, metallic))
    }

    pub fn shader(&self, name: &str) -> Result<(&str, &Shader)> {
        self.shaders
            .get_key_value(name)
            .or_else(|| self.shaders.get_key_value(&self.default_shader))
            .map(|(k, v)| (k.as_str(), v))
            .ok_or_else(|| AppError::not_found(format!("No donor for shader {name}")))
    }
    pub fn donor(&self, name: &str) -> Result<&Donor> {
        self.shader(name)?
            .1
            .donor
            .as_ref()
            .or_else(|| self.shaders.get(&self.default_shader)?.donor.as_ref())
            .ok_or_else(|| AppError::not_found(format!("No donor layout for shader {name}")))
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Shader {
    pub shader_path: String,
    pub binder_name: String,
    pub params: Vec<Template>,
    pub samplers: Vec<Sampler>,
    pub donor: Option<Donor>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Template {
    pub name: String,
    #[serde(rename = "Type")]
    ty: String,
    value: String,
}

impl Template {
    pub fn param(&self) -> Result<Param> {
        let fields: Vec<_> = self.value.split(',').filter(|s| !s.is_empty()).map(str::trim).collect();
        let invalid = || AppError::invalid(format!("Invalid {} for {}: {}", self.ty, self.name, self.value));
        let mut floats = fields.iter().map(|s| sb_params::parse_f32(s).map_err(|_| invalid()));
        let int = |index: usize| fields.get(index).ok_or_else(invalid)?.parse().map_err(|_| invalid());
        macro_rules! floats {
            ($n:expr) => {
                floats.by_ref().take($n).collect::<Result<Vec<_>>>()?.try_into().map_err(|_| invalid())?
            };
        }
        let value = match self.ty.as_str() {
            "Bool" => ParamValue::Bool(self.value == "true"),
            "Int" => ParamValue::Int(int(0)?),
            "Int2" => ParamValue::Int2([int(0)?, int(1)?]),
            "Float" => ParamValue::Float(floats.next().ok_or_else(invalid)??),
            "Float2" => ParamValue::Float2(floats!(2)),
            "Float3" => ParamValue::Float3(floats!(3)),
            "Float4" => ParamValue::Float4(floats!(4)),
            "Float5" => ParamValue::Float5(floats!(5)),
            _ => return Err(invalid()),
        };
        Ok(Param { name: self.name.clone(), key: 0, value })
    }
}

pub fn formatted(value: &ParamValue) -> String {
    use sb_params::format_f32;
    use ParamValue::*;
    let floats = |v: &[f32]| v.iter().copied().map(format_f32).collect::<Vec<_>>().join(",");
    match value {
        Bool(b) => b.to_string(),
        Int(n) => n.to_string(),
        Int2([a, b]) => format!("{a},{b}"),
        Float(n) => format_f32(*n),
        Float2(v) => floats(v),
        Float3(v) => floats(v),
        Float4(v) => floats(v),
        Float5(v) => floats(v),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Sampler {
    #[serde(rename = "Type")]
    pub ty: String,
    pub role: String,
    pub rank: usize,
    pub unk14: [f32; 2],
    pub fallback_path: String,
}

fn regex<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<Regex>, D::Error> {
    Option::<String>::deserialize(d)?
        .map(|s| Regex::new(&format!("(?i){s}")).map_err(serde::de::Error::custom))
        .transpose()
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Rule {
    pub id: String,
    #[serde(deserialize_with = "regex")]
    base: Option<Regex>,
    #[serde(deserialize_with = "regex")]
    name: Option<Regex>,
    blend: Option<u8>,
    all: Vec<String>,
    any: Option<Vec<String>>,
    none: Vec<String>,
    metallic: Option<bool>,
    pub shader: Option<String>,
    pub slots: BTreeMap<String, usize>,
    pub drop: bool,
    pub mask_slot: Option<usize>,
    pub mask_weights: String,
    pub tint: bool,
    pub tint_strength: Option<String>,
    pub up_vector: Option<String>,
    pub hard_blend: bool,
    pub mask_sharpness: Vec<String>,
    pub keep_template_params: bool,
    pub use_template_textures: bool,
    pub status: String,
    pub note: String,
}

struct MtdName<'a> {
    name: &'a str,
    base: &'a str,
    blend: u8,
    tokens: BTreeSet<String>,
}
impl<'a> MtdName<'a> {
    fn new(name: &'a str) -> Self {
        let base = name
            .split_inclusive(']')
            .next()
            .filter(|s| s.ends_with(']'))
            .unwrap_or_else(|| name.split('_').next().unwrap_or(""));
        let mut tokens = BTreeSet::new();
        let mut blend = 0;
        for token in name[base.len()..].split('_').filter(|s| !s.is_empty()) {
            let token = token.to_lowercase();
            if let [digit @ b'0'..=b'9', b'm'] = token.as_bytes() {
                blend = digit - b'0';
            } else {
                tokens.insert(token);
            }
        }
        Self { name, base, blend, tokens }
    }
}
impl Rule {
    fn matches(&self, mtd: &MtdName, metallic: bool) -> bool {
        self.blend.is_none_or(|b| b == mtd.blend)
            && self.metallic.is_none_or(|m| m == metallic)
            && self.base.as_ref().is_none_or(|re| re.is_match(mtd.base).unwrap_or(false))
            && self.name.as_ref().is_none_or(|re| re.is_match(mtd.name).unwrap_or(false))
            && self.all.iter().all(|t| mtd.tokens.contains(t))
            && self.any.as_ref().is_none_or(|any| any.iter().any(|t| mtd.tokens.contains(t)))
            && !self.none.iter().any(|t| mtd.tokens.contains(t))
    }
}

fn role(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    for (role, parts) in [
        ("L", &["lightmap", "doltexture"][..]),
        ("D", &["detail"]),
        ("A", &["diffuse", "albedo"]),
        ("M", &["specular", "reflectance", "metallic"]),
        ("S", &["shininess"]),
        ("N", &["bumpmap", "normal"]),
        ("E", &["emissive"]),
        ("B", &["mask", "blend"]),
        ("H", &["height", "displacement", "parallax"]),
    ] {
        if parts.iter().any(|part| lower.contains(part)) {
            return role;
        }
    }
    "X"
}

pub fn layer(name: &str) -> (&'static str, usize) {
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let n = name[stem.len()..].parse::<usize>().unwrap_or(0);
    (role(name), if stem.ends_with('_') { n } else { n.saturating_sub(1) })
}
pub fn rank<'a>(names: impl Iterator<Item = &'a str>) -> Vec<(&'static str, usize)> {
    let layers: Vec<_> = names.map(layer).collect();
    let albedo: BTreeSet<_> = layers.iter().filter(|(r, _)| *r == "A").map(|(_, layer)| *layer).collect();
    let mut masks = 0;
    layers
        .into_iter()
        .map(|(role, layer)| {
            let rank = albedo.iter().position(|l| *l == layer);
            if role == "D" || (role == "N" && rank.is_none() && !albedo.is_empty()) {
                ("O", 0)
            } else if role == "B" {
                masks += 1;
                ("B", masks - 1)
            } else {
                (role, rank.unwrap_or(if albedo.is_empty() { layer } else { 0 }))
            }
        })
        .collect()
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Surfaces {
    pub remap: BTreeMap<u32, u32>,
    pub needs_new_row: BTreeMap<u32, u32>,
}
impl Surfaces {
    pub fn map(&self, id: u32) -> (u32, bool) {
        let surface = id % 100;
        let new = self.needs_new_row.get(&surface);
        let target = new.or_else(|| self.remap.get(&surface)).copied().unwrap_or(surface);
        ((id / 100 * 100).saturating_add(target), new.is_some())
    }
}

#[derive(Debug, Default)]
pub struct HitFilter {
    kept: BTreeMap<u8, usize>,
    replaced: BTreeMap<u8, usize>,
}
impl HitFilter {
    pub fn er(&mut self, id: u8) -> u8 {
        if matches!(id, 8 | 9 | 11 | 13 | 15 | 16 | 17 | 19 | 20 | 21 | 22 | 23 | 24 | 29) {
            *self.kept.entry(id).or_default() += 1;
            id
        } else {
            *self.replaced.entry(id).or_default() += 1;
            8
        }
    }
    pub fn summary(&self) -> String {
        let list =
            |map: &BTreeMap<u8, usize>| map.iter().map(|(id, n)| format!("{id} x{n}")).collect::<Vec<_>>().join(", ");
        let kept = if self.kept.is_empty() { "none".to_string() } else { list(&self.kept) };
        let mut result = format!("hit filters kept: {kept}");
        if !self.replaced.is_empty() {
            result.push_str(&format!("; set to 8 (no ER collision uses them): {}", list(&self.replaced)));
        }
        result
    }
}
