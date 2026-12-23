use std::collections::BTreeMap;

use indexmap::IndexMap;
use sb_params::format_f32;
use sb_resources::material_definitions::{short_param, texture_slot, Deformer, ShaderKeys, ShaderTable};
use sb_settings::Localization;
use serde::Serialize;

use super::{short_name, EntryList, EntryRef, Material, Value};

/// What the tables of the renderer say about the shader of a material: what each param does and what each texture slot is
/// for (`MaterialShaderInfo`). The tables are looked up as for the renderer, so that it is what a viewport uses.
#[derive(Debug, Clone, Default)]
pub struct ShaderInfo {
    pub name: String,
    /// Whether any of the tables has it.
    pub is_known: bool,
    pub deformer: Deformer,
    /// By the param's name without that of the shader, in lower case, with that name as the tables have it.
    pub params: IndexMap<String, (String, Vec<ShaderUse>)>,
    pub slots: BTreeMap<i32, Vec<ShaderUse>>,
    /// The UV group of a slot. The material has its tiling in the param [`tiling_param`].
    pub groups: BTreeMap<i32, String>,
    /// The UV set of the mesh that a slot is sampled with.
    pub uv_sets: BTreeMap<i32, String>,
}

/// One use of a param or slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShaderUse {
    /// The end of its text's key, `MAT_Shader_Section_<section>`.
    pub section: &'static str,
    /// The field it fills in the table, `Layers[0].Sharpness`. For a param of the engine the end of its text's key, for a
    /// tiling the slots. Can be empty.
    pub detail: String,
    /// The slot whose texture it changes.
    pub slot: Option<i32>,
}

/// A texture slot of the shader or of the material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShaderSlot<'a> {
    pub slot: i32,
    /// The type of the material's sampler or texture. `None` when the shader has a slot that the material has nothing for.
    pub sampler: Option<&'a str>,
    pub group: Option<&'a str>,
    /// The value of the group's param, when the material has it.
    pub tiling: Option<String>,
    pub uv_set: Option<&'a str>,
    pub uses: Vec<String>,
}

/// The fields with the number of a slot.
const SLOT_FIELDS: [&str; 11] = [
    "Albedo",
    "Normal",
    "Mask",
    "DetailMask",
    "Texture",
    "Slot",
    "Cut",
    "Masked",
    "BackAlbedo",
    "BackNormal",
    "StackWeightMap",
];

/// What the renderer reads by its name, whatever the shader, with the end of the key of its text.
const ENGINE_PARAMS: [(&str, &str); 9] = [
    ("g_BlendMode", "BlendMode"),
    ("g_AlphaRef", "AlphaRef"),
    ("g_GX_PrimCullNone", "CullNone"),
    ("g_GX_bDisableDepthWrite", "DisableDepthWrite"),
    ("g_GX_bMeshDecal", "MeshDecal"),
    ("g_DiffuseMapColor", "DiffuseColor"),
    (STATIC_SWITCH, "StaticSwitch"),
    ("g_TexScroll_0", "TexScroll"),
    ("g_LightingType", "LightingType"),
];

/// The param that chooses the permutation of the shader.
const STATIC_SWITCH: &str = "GXFT_SATStaticSwitch";
const TILING: &str = "_CommonUV-UVParam";

/// The param with the tiling of a UV group, `group_0_CommonUV-UVParam`.
pub fn tiling_param(group: &str) -> String {
    format!("{group}{TILING}")
}

impl ShaderInfo {
    pub fn of(material: &Material, table: &ShaderTable) -> Self {
        let permutation = match (material, param(material, STATIC_SWITCH)) {
            (Material::Matbin(_), Some(Value::Ints(values))) if values.len() == 1 => values[0],
            _ => 0,
        };
        Self::new(short_name(material.shader_path()), permutation, table)
    }

    /// `permutation` is the static switch of the material.
    pub fn new(shader: &str, permutation: i32, table: &ShaderTable) -> Self {
        let keys = ShaderKeys::new(shader, permutation);
        let mut info = Self { name: shader.to_owned(), ..Self::default() };
        if let Some(entry) = table.shaders.get(shader) {
            info.is_known = true;
            info.deformer = entry.deformer;
            for (role, param) in sorted(&entry.params) {
                info.add_params(param, "Deformer", role, None);
            }
            for (role, slot) in sorted(&entry.textures) {
                info.add_slot(*slot, "Deformer", role);
            }
        }
        if let Some(inputs) = keys.find(&table.texture_inputs) {
            info.is_known = true;
            for (slot, input) in sorted(inputs) {
                info.slots.entry(*slot).or_default();
                info.add(Some(input), "TextureInput", Some(*slot));
            }
        }
        info.add(keys.find(&table.blends), "Blend", None);
        info.add(keys.find(&table.details), "Detail", None);
        info.add(keys.find(&table.magma), "Magma", None);
        info.add(keys.find(&table.emissive_masks), "EmissiveMask", None);
        info.add(table.water.get(shader), "Water", None);
        info.add(table.fur.get(shader), "Fur", None);
        if let Some(offsets) = table.metallic.get(shader) {
            info.is_known = true;
            for (slot, offset) in sorted(offsets) {
                info.slots.entry(*slot).or_default();
                info.add_params(offset, "Metallic", "Offset", Some(*slot));
            }
        }
        if let Some(groups) = table.texture_groups.get(shader) {
            info.is_known = true;
            info.groups = groups.iter().map(|(slot, group)| (*slot, group.clone())).collect();
        }
        if let Some(sets) = table.uv_sets.get(shader) {
            info.uv_sets = sets.iter().map(|(slot, set)| (*slot, set.clone())).collect();
        }
        info
    }

    /// Adds everything that an entry of a table names.
    fn add(&mut self, recipe: Option<&impl Serialize>, section: &'static str, slot: Option<i32>) {
        let Some(recipe) = recipe else { return };
        self.is_known = true;
        self.add_fields(&serde_json::to_value(recipe).unwrap_or_default(), section, "", slot);
    }

    /// The params are in the texts, and the slots in fields with certain names. A list of texts is passed over as in C#,
    /// which concerns the `DetailChannels` of AC6's and Nightreign's blends: their params say nothing of it.
    fn add_fields(&mut self, recipe: &serde_json::Value, section: &'static str, path: &str, slot: Option<i32>) {
        use serde_json::Value;
        let number = |value: &Value| value.as_i64().and_then(|slot| i32::try_from(slot).ok());
        for (name, value) in recipe.as_object().into_iter().flatten() {
            let field = if path.is_empty() { name.clone() } else { format!("{path}.{name}") };
            match value {
                Value::String(text) => self.add_params(text, section, &field, slot),
                Value::Number(_) if SLOT_FIELDS.contains(&name.as_str()) => {
                    number(value).into_iter().for_each(|slot| self.add_slot(slot, section, &field));
                }
                Value::Array(slots) if name.ends_with("Slots") => {
                    slots.iter().filter_map(number).for_each(|slot| self.add_slot(slot, section, &field));
                }
                Value::Array(items) => {
                    for (index, item) in items.iter().enumerate() {
                        self.add_fields(item, section, &format!("{field}[{index}]"), slot);
                    }
                }
                _ => {}
            }
        }
    }

    fn add_params(&mut self, text: &str, section: &'static str, detail: &str, slot: Option<i32>) {
        for name in shader_params(text) {
            let (_, uses) =
                self.params.entry(name.to_ascii_lowercase()).or_insert_with(|| (name.to_owned(), Vec::new()));
            let new = ShaderUse { section, detail: detail.to_owned(), slot };
            if !uses.contains(&new) {
                uses.push(new);
            }
        }
    }

    fn add_slot(&mut self, slot: i32, section: &'static str, detail: &str) {
        let uses = self.slots.entry(slot).or_default();
        let new = ShaderUse { section, detail: detail.to_owned(), slot: None };
        if !uses.contains(&new) {
            uses.push(new);
        }
    }

    /// What a param, sampler or texture is used for, with what the renderer reads of any material.
    pub fn uses(&self, entry: EntryRef) -> Vec<ShaderUse> {
        match entry {
            EntryRef::MtdParam(_) | EntryRef::MatbinParam(_) => self.uses_of_param(entry.name()),
            EntryRef::Texture(_) | EntryRef::Sampler(_) => {
                let slot = texture_slot(entry.name()).and_then(|(slot, _)| self.slots.get(&slot));
                slot.cloned().unwrap_or_default()
            }
        }
    }

    pub fn uses_of_param(&self, name: &str) -> Vec<ShaderUse> {
        let mut uses = Vec::new();
        let mut add = |section, detail: String| uses.push(ShaderUse { section, detail, slot: None });
        if let Some((_, engine)) = ENGINE_PARAMS.iter().find(|(param, _)| *param == name) {
            add("Engine", (*engine).to_owned());
        }
        if let Some(group) = name.strip_suffix(TILING).filter(|group| is_group(group)) {
            let slots = self.groups.iter().filter(|(_, other)| *other == group).map(|(slot, _)| slot.to_string());
            add("Tiling", slots.collect::<Vec<_>>().join(", "));
        }
        let own = self.params.get(&short_param(name).to_ascii_lowercase());
        uses.extend(own.into_iter().flat_map(|(_, uses)| uses).cloned());
        uses
    }

    /// The texture slots of the shader and of the material, by number (`MaterialShaderPanel.DisplaySlots`).
    pub fn slots<'a>(&'a self, material: &'a Material, words: &Localization) -> Vec<ShaderSlot<'a>> {
        let mut samplers = BTreeMap::new();
        for entry in material.list(material.texture_list()) {
            if let Some((slot, _)) = texture_slot(entry.name()) {
                samplers.entry(slot).or_insert(entry.name());
            }
        }
        let mut slots: Vec<_> = self.groups.keys().chain(self.slots.keys()).chain(samplers.keys()).copied().collect();
        slots.sort_unstable();
        slots.dedup();
        let slot = |slot: i32| {
            let group = self.groups.get(&slot).map(String::as_str);
            let own = self.slots.get(&slot).into_iter().flatten().map(|of| of.text(self, words));
            // The params that change the slot's texture
            let params = self.params.values().flat_map(|(name, uses)| {
                let uses = uses.iter().filter(move |of| of.slot == Some(slot));
                uses.map(move |of| format!("{}: {name}", of.text(self, words)))
            });
            let mut uses: Vec<String> = Vec::new();
            for text in own.chain(params) {
                if !uses.contains(&text) {
                    uses.push(text);
                }
            }
            ShaderSlot {
                slot,
                sampler: samplers.get(&slot).copied(),
                group,
                tiling: group.and_then(|group| param(material, &tiling_param(group))).map(|value| short_text(&value)),
                uv_set: self.uv_sets.get(&slot).map(String::as_str),
                uses,
            }
        };
        slots.into_iter().map(slot).collect()
    }
}

impl ShaderUse {
    /// In one line: `Blend · Layers[0].Sharpness`.
    pub fn text(&self, info: &ShaderInfo, words: &Localization) -> String {
        let section = match (self.section, self.slot) {
            ("Deformer", _) => words.format("MAT_Shader_Section_Deformer", &[&format!("{:?}", info.deformer)]),
            ("TextureInput", Some(slot)) => words.format("MAT_Shader_Section_TextureInput_Slot", &[&slot]),
            ("Engine", _) => return words.get(&format!("MAT_Shader_Engine_{}", self.detail)).to_owned(),
            ("Tiling", _) => return words.format("MAT_Shader_Section_Tiling", &[&self.detail]),
            (section, _) => words.get(&format!("MAT_Shader_Section_{section}")).to_owned(),
        };
        if self.detail.is_empty() {
            section
        } else {
            format!("{section} · {}", self.detail)
        }
    }
}

/// The entries of a map in an order that is always the same. In C# it is that of the file.
fn sorted<K: Ord, V>(map: &std::collections::HashMap<K, V>) -> Vec<(&K, &V)> {
    let mut entries: Vec<_> = map.iter().collect();
    entries.sort_unstable_by_key(|(key, _)| *key);
    entries
}

fn param(material: &Material, name: &str) -> Option<Value> {
    material.list(EntryList::Params).find(|param| param.name() == name)?.value()
}

/// `group_` and digits.
fn is_group(name: &str) -> bool {
    name.strip_prefix("group_").is_some_and(|number| !number.is_empty() && number.bytes().all(|c| c.is_ascii_digit()))
}

/// The params in an expression of the tables, by the pattern `snp_\d+_[A-Za-z]+\d*_\d+`.
fn shader_params(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || loop {
        rest = &rest[rest.find("snp_")?..];
        let Some(length) = param_length(rest) else {
            rest = &rest["snp_".len()..];
            continue;
        };
        let (name, after) = rest.split_at(length);
        rest = after;
        return Some(name);
    })
}

/// How long the param at the start of a text is.
fn param_length(text: &str) -> Option<usize> {
    let text = text.as_bytes();
    let run = |start: usize, is_part: fn(&u8) -> bool| start + text[start..].iter().take_while(|c| is_part(c)).count();
    let some = |start: usize, end: usize| (end > start).then_some(end);
    let underscore = |at: usize| (text.get(at) == Some(&b'_')).then_some(at + 1);
    let start = "snp_".len();
    let ty = underscore(some(start, run(start, u8::is_ascii_digit))?)?;
    let end = some(ty, run(ty, u8::is_ascii_alphabetic))?;
    let number = underscore(run(end, u8::is_ascii_digit))?;
    some(number, run(number, u8::is_ascii_digit))
}

/// Several floats with three decimals at most, anything else whole.
fn short_text(value: &Value) -> String {
    match value {
        Value::None => String::new(),
        Value::Bool(value) => sb_core::props::format(&sb_fields::Value::Bool(*value)),
        Value::Ints(values) => values.iter().map(i32::to_string).collect::<Vec<_>>().join(", "),
        Value::Floats(values) if values.len() == 1 => format_f32(values[0]),
        Value::Floats(values) => values.iter().map(|value| three_decimals(*value)).collect::<Vec<_>>().join(", "),
    }
}

/// The format `0.###` of .NET, which rounds the first 7 digits of the number, halves away from zero.
fn three_decimals(value: f32) -> String {
    if !value.is_finite() {
        return format_f32(value);
    }
    let text = format!("{:.6e}", value.abs());
    let (digits, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let mut digits: u64 = digits.replace('.', "").parse().unwrap_or(0);
    let decimals = 6 - exponent.parse::<i32>().unwrap_or(0);
    // Up to 10^38, so the zeros at the end are only text
    let zeros = "0".repeat((-decimals).max(0) as usize);
    let mut decimals = decimals.max(0) as u32;
    if decimals > 3 {
        let unit = 10_u64.checked_pow(decimals - 3).unwrap_or(u64::MAX);
        digits = (digits + unit / 2) / unit;
        decimals = 3;
    }
    let unit = 10_u64.pow(decimals);
    let fraction = format!("{:0width$}", digits % unit, width = decimals as usize);
    let fraction = fraction.trim_end_matches('0');
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let point = if fraction.is_empty() { "" } else { "." };
    format!("{sign}{}{zeros}{point}{fraction}", digits / unit)
}
