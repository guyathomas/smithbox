//! The made-up materials of the C# generator (tauri/parity-app/Generators/RendererMaterialDefinitions.cs), made here a
//! second time from the shipped tables. Every step has to ask for its random numbers in the generator's order.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use sb_assets::{matbin, mtd, Matbin, Mtd};
use sb_io::Vector2;
use serde::Deserialize;
use serde_json::Value;

/// The names the materials are made from.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Pools {
    kinds: Vec<String>,
    shaders: Vec<String>,
    roles: Vec<String>,
    params: serde_json::Map<String, Value>,
    pub textures: Vec<String>,
    specials: Vec<Value>,
}

/// What the tables say about one key.
#[derive(Default)]
struct Hints {
    params: Vec<String>,
    /// The slot's name (`7`, or `A0` for a texture array) and its role.
    slots: Vec<(String, String)>,
    by_name: bool,
}

pub struct Inputs<'a> {
    game: String,
    pools: &'a Pools,
    hints: HashMap<String, Hints>,
}

pub enum Source {
    Matbin(Matbin),
    Mtd(Mtd),
}

pub struct Material {
    pub name: String,
    pub source: Source,
    pub gloss_in_specular: bool,
    /// Whether the FLVER's material gives a path, by type.
    pub flver_files: HashMap<String, bool>,
    pub routed_types: Vec<Option<String>>,
}

struct Texture {
    r#type: String,
    path: String,
    scale: Vector2,
    uv_number: i32,
}

impl Hints {
    fn add_param(&mut self, name: String) {
        if !self.params.contains(&name) {
            self.params.push(name);
        }
    }

    fn add_slot(&mut self, slot: &str, role: &str) {
        if self.slots.iter().all(|(other, _)| other != slot) {
            self.slots.push((slot.to_owned(), role.to_owned()));
        }
    }
}

impl<'a> Inputs<'a> {
    /// From the table files of a game.
    pub fn shipped(folder: &Path, game: &str, pools: &'a Pools) -> Self {
        let mut inputs = Self { game: game.to_owned(), pools, hints: HashMap::new() };
        for kind in &pools.kinds {
            let Ok(text) = fs::read_to_string(folder.join(format!("{game}{kind}.json"))) else {
                continue;
            };
            let json: Value = serde_json::from_str(&text).unwrap();
            let entries = if kind.is_empty() { &json["Shaders"] } else { &json };
            for (key, entry) in entries.as_object().unwrap() {
                inputs.add(kind, key, entry);
            }
        }
        inputs
    }

    /// From entries that belong to no game, each with its section and key.
    pub fn made_up(name: &str, entries: &[(String, String, Value)], pools: &'a Pools) -> Self {
        let mut inputs = Self { game: name.to_owned(), pools, hints: HashMap::new() };
        for (section, key, entry) in entries {
            let kind = match section.as_str() {
                "Shaders" => String::new(),
                "Slots" => "_ChrCustomize".to_owned(),
                _ => format!("_{section}"),
            };
            inputs.add(&kind, key, entry);
        }
        inputs
    }

    fn add(&mut self, kind: &str, key: &str, entry: &Value) {
        let hints = self.hints.entry(key.to_owned()).or_default();
        hints.by_name |= kind == "_ChrCustomize";
        walk(hints, kind, "", entry);
    }

    /// Every shader of the tables with every permutation they have of it, and the shaders that are in none.
    pub fn keys(&self) -> BTreeMap<String, (String, i32)> {
        let keys = self.hints.keys().chain(&self.pools.shaders).map(|key| {
            let (shader, permutation) = key.rsplit_once('@').unwrap_or((key, "0"));
            (format!("{shader}@{permutation}"), (shader.to_owned(), permutation.parse().unwrap()))
        });
        keys.collect()
    }

    /// How many ways to fill a shader's material in. The few recipes of characters have parts that seldom come together,
    /// so those get more. So do two of Bloodborne's shaders, whose rules need several textures or params of an MTD.
    pub fn variants(&self, shader: &str) -> usize {
        if self.game == "BB" && matches!(shader, "GXFlver_Col" | "GXFlver_ColDifSpcMulMask") {
            400
        } else if self.hints.get(shader).is_some_and(|hints| hints.by_name) {
            40
        } else {
            4
        }
    }

    /// Of each four, the first sets every value, the second leaves some out (one in six has no files at all), the third gives
    /// them other types and hard values, and the fourth is an MTD.
    pub fn material(&self, shader: &str, permutation: i32, number: usize) -> Material {
        let mut random = SplitMix::new(&format!("{}|{shader}@{permutation}|{number}", self.game));
        let variant = number % 4;
        let own = format!("{shader}@{permutation}");
        let first = format!("{shader}@0");
        let keys = [Some(own.as_str()), (permutation != 0).then_some(first.as_str()), Some(shader)];
        let known: Vec<_> = keys.into_iter().flatten().filter_map(|key| self.hints.get(key)).collect();
        let mut hints = Hints { by_name: known.iter().any(|hints| hints.by_name), ..Hints::default() };
        for other in &known {
            other.params.iter().for_each(|name| hints.add_param(name.clone()));
            other.slots.iter().for_each(|(slot, role)| hints.add_slot(slot, role));
        }
        let unknown = known.is_empty();
        // A shader without a table has a texture of each role, as has one whose tables name no albedo
        if hints.slots.iter().all(|(_, role)| role != "AlbedoMap") {
            for (i, role) in self.pools.roles.iter().enumerate() {
                hints.add_slot(&i.to_string(), role);
            }
        }

        let shader_path = match variant {
            0 => format!(r"N:\SPRJ\data\Shader\{shader}.spx"),
            1 if hints.by_name => r"N:\SPRJ\data\Shader\C[Other].spx".to_owned(),
            2 => format!("shader/{shader}.spx"),
            _ => format!("{shader}.spx"),
        };
        let params = self.params(&mut random, &hints, unknown, permutation, variant);
        let textures = self.textures(&mut random, &hints, unknown, variant);
        let gloss_in_specular = random.below(2) == 0;

        let mut flver_files = HashMap::new();
        let mut routed_types = Vec::new();
        for texture in &textures {
            routed_types.push(Some(texture.r#type.clone()));
            let given = random.below(3);
            if given > 0 {
                flver_files.entry(texture.r#type.clone()).or_insert(given == 2);
            }
        }
        routed_types.push(None);
        let first = random.below(4);
        routed_types.extend(self.pools.textures.iter().skip(first).step_by(4).cloned().map(Some));

        let source = if variant == 3 {
            Source::Mtd(Mtd {
                shader_path,
                params: params.into_iter().map(|(name, value)| mtd::Param { name, value: mtd_value(value) }).collect(),
                textures: textures
                    .into_iter()
                    .map(|t| mtd::Texture {
                        r#type: t.r#type,
                        path: t.path,
                        uv_number: t.uv_number,
                        ..Default::default()
                    })
                    .collect(),
                ..Mtd::default()
            })
        } else {
            Source::Matbin(Matbin {
                shader_path,
                params: params.into_iter().map(|(name, value)| matbin::Param { name, value, key: 0 }).collect(),
                samplers: textures
                    .into_iter()
                    .map(|t| matbin::Sampler { r#type: t.r#type, path: t.path, unk14: t.scale, key: 0 })
                    .collect(),
                ..Matbin::default()
            })
        };
        let name = if variant == 1 { format!("{shader}.matxml") } else { "test".to_owned() };
        Material { name, source, gloss_in_specular, flver_files, routed_types }
    }

    fn params(
        &self,
        random: &mut SplitMix,
        hints: &Hints,
        unknown: bool,
        permutation: i32,
        variant: usize,
    ) -> Vec<(String, matbin::ParamValue)> {
        const TYPES: [&str; 8] = ["Bool", "Int", "Int2", "Float", "Float2", "Float3", "Float4", "Float5"];
        let mut params = Vec::new();
        let mut add = |random: &mut SplitMix, name: &str, mut r#type: &'static str| {
            if variant > 0 && random.below(5) == 0 {
                return;
            }
            let changes = match variant {
                2 => random.below(3) > 0,
                3 => random.below(12) == 0,
                _ => false,
            };
            if changes {
                r#type = TYPES[random.below(8)];
            }
            let prefix = if name.starts_with("snp_") && variant != 2 { "M_Test__" } else { "" };
            params.push((format!("{prefix}{name}"), self.value(random, r#type, variant == 2)));
        };
        let known = |name: &str| TYPES.into_iter().find(|other| *other == name);

        for name in &hints.params {
            let mut parts = name.split('_');
            let r#type = if name.contains("-UVParam") {
                "Float2"
            } else if let (Some("snp"), Some(_), Some(r#type)) = (parts.next(), parts.next(), parts.next()) {
                match r#type {
                    "float2" => "Float2",
                    "float3" => "Float3",
                    "float4" => "Float4",
                    "color" => "Float5",
                    "bool" => "Bool",
                    "int" => "Int",
                    _ => "Float",
                }
            } else {
                self.pools.params.get(name).and_then(|name| known(name.as_str()?)).unwrap_or("Float3")
            };
            add(random, name, r#type);
        }
        for (name, r#type) in &self.pools.params {
            if random.below(4) < if unknown { 3 } else { 1 } {
                add(random, name, r#type.as_str().and_then(known).unwrap());
            }
        }

        let switch = "GXFT_SATStaticSwitch";
        if variant == 2 {
            add(random, switch, "Int");
        } else if permutation != 0 {
            let value = match variant {
                1 => matbin::ParamValue::Float(permutation as f32 + 0.75),
                _ => matbin::ParamValue::Int(permutation),
            };
            params.push((switch.to_owned(), value));
        }
        params
    }

    fn value(&self, random: &mut SplitMix, r#type: &str, hard: bool) -> matbin::ParamValue {
        use matbin::ParamValue;
        match r#type {
            "Bool" => ParamValue::Bool(random.below(3) > 0),
            "Int" => ParamValue::Int(random.below(7) as i32 - 1),
            "Int2" => ParamValue::Int2([random.below(300) as i32, random.below(300) as i32]),
            "Float" => ParamValue::Float(self.number(random, hard)),
            "Float2" => ParamValue::Float2(self.numbers(random, hard)),
            "Float3" => ParamValue::Float3(self.numbers(random, hard)),
            "Float4" => ParamValue::Float4(self.numbers(random, hard)),
            _ => ParamValue::Float5(self.numbers(random, hard)),
        }
    }

    fn numbers<const N: usize>(&self, random: &mut SplitMix, hard: bool) -> [f32; N] {
        std::array::from_fn(|_| self.number(random, hard))
    }

    fn number(&self, random: &mut SplitMix, hard: bool) -> f32 {
        if hard && random.below(16) == 0 {
            return float(&self.pools.specials[random.below(self.pools.specials.len())]);
        }
        match random.below(8) {
            0 => 0.0,
            1 => 1.0,
            2 => 0.5,
            3 => random.below(10) as f32,
            _ => (random.below(20001) as i32 - 10000) as f32 / 3000.0,
        }
    }

    fn textures(&self, random: &mut SplitMix, hints: &Hints, unknown: bool, variant: usize) -> Vec<Texture> {
        let mut textures = Vec::new();
        let no_files = variant == 1 && random.below(6) == 0;
        let mut add = |random: &mut SplitMix, r#type: String, slot: &str| {
            let has_file = random.below(10) >= [0, 3, 2, 9][variant] && !no_files;
            let path = if has_file { format!(r"N:\Test\{slot}.tif") } else { String::new() };
            let mut scale = Vector2::default();
            if matches!(variant, 1 | 2) && random.below(4) == 0 {
                scale.x = self.number(random, variant == 2);
                scale.y = self.number(random, variant == 2);
            }
            textures.push(Texture { r#type, path, scale, uv_number: random.below(5) as i32 });
        };

        let mut counts: HashMap<&str, usize> = HashMap::new();
        for (slot, given) in &hints.slots {
            let roles = &self.pools.roles;
            let role = if variant == 2 && random.below(6) == 0 { &roles[random.below(roles.len())] } else { given };
            let count = counts.entry(role).or_default();
            let mut number = *count;
            *count += 1;
            if variant > 0 {
                if random.below(8) == 0 {
                    continue;
                }
                number = random.below(5);
            }
            let suffix = if random.below(6) == 0 { String::new() } else { format!("_{number}") };
            let kind = slot.strip_prefix('A').map_or_else(|| format!("_{slot}"), |slot| format!("Array_{slot}"));
            let r#type = format!("M_Test__snp_Texture2D{kind}_{role}{suffix}");
            add(random, r#type.clone(), slot);
            if variant == 2 && random.below(8) == 0 {
                add(random, r#type, &format!("{slot}b"));
            }
        }
        for r#type in &self.pools.textures {
            if random.below(9) < if unknown { 3 } else { 1 } {
                add(random, r#type.clone(), "g");
            }
        }
        textures
    }
}

/// A number of a fixture, where NaN and the infinities are texts.
pub fn float(value: &Value) -> f32 {
    value.as_f64().map_or_else(|| value.as_str().unwrap().parse().unwrap(), |value| value as f32)
}

fn walk(hints: &mut Hints, kind: &str, property: &str, value: &Value) {
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    match value {
        Value::Object(children) => {
            for (name, child) in children {
                if is_number(name) {
                    let roles = ["AlbedoMap", "NormalMap", "Mask1Map", "MetallicMap"];
                    let role = if kind == "_Metallic" { 3 } else { name.parse::<usize>().unwrap() % 4 };
                    hints.add_slot(name, roles[role]);
                }
                walk(hints, kind, if property == "Textures" { property } else { name }, child);
            }
        }
        Value::Array(children) => children.iter().for_each(|child| walk(hints, kind, property, child)),
        Value::Number(number) => {
            if let Some(slot) = number.as_i64() {
                if let Some(role) = role_of(kind, property, slot) {
                    hints.add_slot(&slot.to_string(), role);
                }
            }
        }
        Value::String(text) => {
            if matches!(kind, "_Paint" | "_Laser") && is_number(text.trim_start_matches('A')) {
                if let Some(role) = role_of(kind, property, 0) {
                    hints.add_slot(text, role);
                }
            }
            let names = text.split([' ', '+', '*', ':']);
            for name in names.filter(|name| name.contains('_') && name.starts_with(|c: char| c.is_ascii_alphabetic())) {
                let parts: Vec<_> = name.split('_').collect();
                hints.add_param(match parts[..] {
                    _ if name.starts_with("group_") => format!("{name}_CommonUV-UVParam"),
                    ["snp", _, _, _, _] => parts[..4].join("_"),
                    _ => name.to_owned(),
                });
            }
        }
        _ => {}
    }
}

fn role_of(kind: &str, property: &str, slot: i64) -> Option<&'static str> {
    Some(match property {
        "Albedo" | "BackAlbedo" | "Cut" | "Masked" | "Strands" | "Base" | "Stubble" => "AlbedoMap",
        "Normal" | "BackNormal" | "BaseNormal" | "StackWeightMap" => "NormalMap",
        "Mask" | "Masks" | "DetailMask" => "BlendMask",
        "Slot" if kind == "_Water" => "NormalMap",
        "Slot" | "Texture" | "Textures" | "Detail" | "Height" => "Mask1Map",
        "FirstUvSlots" | "SecondUvSlots" | "ThirdUvSlots" if slot % 2 == 0 => "AlbedoMap",
        "FirstUvSlots" | "SecondUvSlots" | "ThirdUvSlots" => "NormalMap",
        _ => return None,
    })
}

pub fn mtd_value(value: matbin::ParamValue) -> mtd::ParamValue {
    use matbin::ParamValue as From;
    use mtd::ParamValue as To;
    match value {
        From::Bool(value) => To::Bool(value),
        From::Int(value) => To::Int(value),
        From::Int2(value) => To::Int2(value),
        From::Float(value) => To::Float(value),
        From::Float2(value) => To::Float2(value),
        From::Float3(value) => To::Float3(value),
        From::Float4(value) => To::Float4(value),
        // An MTD has no colors with an intensity
        From::Float5([r, g, b, a, _]) => To::Float4([r, g, b, a]),
    }
}

/// SplitMix64, as the generator has it.
pub struct SplitMix(u64);

impl SplitMix {
    pub fn new(seed: &str) -> Self {
        Self(fnv(seed))
    }

    pub fn below(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % count as u64) as usize
    }
}

pub fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, b| (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}
