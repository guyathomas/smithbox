//! What the C# makes of made-up materials for every shader the shipped tables name (see `inputs`), and where it puts
//! their textures. The same for made-up tables, which reach the rules that the shipped ones don't. The fixtures have a hash of
//! each result and a few whole ones.

mod inputs;

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use inputs::{float, fnv, Inputs, Material, Pools, Source};
use sb_contract::ProjectType;
use sb_resources::material_definitions::*;
use sb_settings::{Assets, ViewportSettings};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/material_definitions").join(name)
}

fn text(name: &str) -> String {
    fs::read_to_string(fixture(name)).unwrap()
}

/// A value as the generator writes it before it is hashed.
fn append(text: &mut String, value: &Value) {
    match value {
        Value::Null => text.push_str("null"),
        Value::Bool(value) => write!(text, "{value}").unwrap(),
        Value::Number(number) if number.is_f64() => {
            write!(text, "{:08x}", (number.as_f64().unwrap() as f32).to_bits()).unwrap();
        }
        Value::Number(number) => write!(text, "{number}").unwrap(),
        Value::String(value) => write!(text, "\"{value}\"").unwrap(),
        Value::Array(values) => {
            text.push('[');
            for value in values {
                append(text, value);
                text.push(',');
            }
            text.push(']');
        }
        Value::Object(values) => {
            let mut values: Vec<_> = values.iter().collect();
            values.sort_by_key(|(name, _)| *name);
            for (name, value) in values {
                write!(text, "{name}:").unwrap();
                append(text, value);
                text.push(';');
            }
        }
    }
}

fn hash(value: &Value) -> String {
    let mut text = String::new();
    append(&mut text, value);
    format!("{:06x}", fnv(&text) >> 40)
}

/// The definition with the C# properties that are methods here.
fn tree(definition: &MaterialDefinition) -> Value {
    let mut tree = serde_json::to_value(definition).unwrap();
    tree["FrpgShader"] = definition.frpg_shader().into();
    tree["ReadsVertexColor"] = definition.reads_vertex_color().into();
    if let Some(detail) = &definition.detail {
        tree["Detail"]["HasStackEntries"] = detail.has_stack_entries().into();
    }
    tree
}

fn route_text(
    definition: Option<&MaterialDefinition>,
    name: Option<&str>,
    metallic: Option<&str>,
    gloss: bool,
) -> String {
    let route = route(definition, name, metallic, gloss);
    let loaded = if route.loaded_elsewhere { "elsewhere" } else { "here" };
    let known = if route.from_known_layers { "known" } else { "unknown" };
    format!("{} {:?} {} {loaded} {known} {}", name.unwrap_or("null"), route.r#use, route.layer, route.reason)
}

fn resolve(material: &Material, table: &ShaderTable, game: ProjectType) -> (Value, Vec<String>) {
    let definition = match &material.source {
        Source::Matbin(matbin) => MaterialDefinition::from_matbin(&material.name, matbin, table),
        Source::Mtd(mtd) => MaterialDefinition::from_mtd(&material.name, mtd, table, game),
    };
    let whole = tree(&definition);
    let definition = Some(&definition);
    let has_file = |name: &str| material.flver_files.get(name).is_some_and(|given| *given);
    let metallic = choose_metallic(definition, has_file);
    let known = if has_known_blend(definition) { "True" } else { "False" };
    let routed = material.routed_types.iter();
    let routes = routed.map(|name| route_text(definition, name.as_deref(), metallic, material.gloss_in_specular));
    let routes = [format!("{known} {}", metallic.unwrap_or_default())].into_iter().chain(routes).collect();
    (whole, routes)
}

/// The first field that differs.
fn difference(path: &str, expected: &Value, actual: &Value) -> Option<String> {
    let differs = match (expected, actual) {
        (Value::Object(expected), Value::Object(actual)) => {
            for (name, actual) in actual {
                let path = format!("{path}.{name}");
                let Some(expected) = expected.get(name) else {
                    return Some(format!("{path} isn't in C#"));
                };
                if let Some(difference) = difference(&path, expected, actual) {
                    return Some(difference);
                }
            }
            expected.len() != actual.len()
        }
        (Value::Array(expected), Value::Array(actual)) if expected.len() == actual.len() => {
            let mut pairs = expected.iter().zip(actual).enumerate();
            return pairs.find_map(|(i, (expected, actual))| difference(&format!("{path}[{i}]"), expected, actual));
        }
        (Value::Number(expected), Value::Number(actual)) if actual.is_f64() => {
            let bits = |number: &serde_json::Number| (number.as_f64().unwrap() as f32).to_bits();
            bits(expected) != bits(actual)
        }
        _ => expected != actual,
    };
    differs.then(|| format!("{path}: {expected} in C#, {actual} here"))
}

/// The whole results there are: those of the fixtures, or all of them (see the generator).
fn whole_results(game: &str) -> HashMap<String, Value> {
    let all = std::env::var_os("SMITHBOX_FULL_FORMS").map(|folder| Path::new(&folder).join(format!("{game}.jsonl")));
    let text = all.map_or_else(|| text("full.jsonl"), |path| fs::read_to_string(path).unwrap());
    let results = text.lines().map(|line| serde_json::from_str::<Value>(line).unwrap());
    let own = results.filter_map(|result| {
        let key = result["Key"].as_str()?.strip_prefix(&format!("{game} "))?.to_owned();
        Some((key, result))
    });
    own.collect()
}

fn pools() -> Pools {
    serde_json::from_str(&text("inputs.json")).unwrap()
}

fn compare_shipped(game: ProjectType) {
    let pools = pools();
    let name = game.to_string();
    compare(&name, game, shader_table(game), &Inputs::shipped(&Assets::path("Material Definitions"), &name, &pools));
}

fn compare(name: &str, game: ProjectType, table: &ShaderTable, inputs: &Inputs) {
    let whole = whole_results(name);
    let expected = text(&format!("{name}.txt"));
    let mut lines = expected.lines();
    let mut failures = Vec::new();

    for (key, (shader, permutation)) in inputs.keys() {
        let mut hashes = Vec::new();
        let mut routes = Vec::new();
        for variant in 0..inputs.variants(&shader) {
            let (definition, own) = resolve(&inputs.material(&shader, permutation, variant), table, game);
            hashes.push(hash(&definition));
            if let Some(whole) = whole.get(&format!("{key} {variant}")) {
                let actual = json!({ "Definition": definition, "Routes": own });
                let parts = ["Definition", "Routes"].into_iter();
                let found = parts.filter_map(|part| difference(part, &whole[part], &actual[part]));
                failures.extend(found.map(|difference| format!("{key} {variant} {difference}")));
            }
            routes.extend(own);
        }
        let actual = format!("{key} {} {}", hashes.join(" "), hash(&routes.join("\n").into()));
        let expected = lines.next().unwrap_or_default();
        if actual != expected {
            failures.push(format!("{expected}\n{actual}"));
        }
    }
    assert_eq!(lines.next(), None);
    let shown = failures.len().min(20);
    assert!(failures.is_empty(), "{name}: {} differences\n{}", failures.len(), failures[..shown].join("\n"));
}

#[test]
fn the_materials_of_armored_core() {
    compare_shipped(ProjectType::AC6);
}

#[test]
fn the_materials_of_elden_ring() {
    compare_shipped(ProjectType::ER);
}

#[test]
fn the_materials_of_nightreign() {
    compare_shipped(ProjectType::NR);
}

#[test]
fn the_materials_of_the_other_games() {
    for game in ProjectType::GAMES {
        if !matches!(game, ProjectType::AC6 | ProjectType::ER | ProjectType::NR) {
            compare_shipped(game);
        }
    }
}

#[test]
fn the_materials_of_made_up_tables() {
    fn section<T: DeserializeOwned>(entries: &[(String, String, Value)], name: &str) -> HashMap<String, T> {
        let own = entries.iter().filter(|(section, ..)| section == name);
        own.map(|(_, key, entry)| (key.clone(), serde_json::from_value(entry.clone()).unwrap())).collect()
    }

    let file = text("made_up.jsonl");
    let lines = file.lines().map(|line| {
        let line: Value = serde_json::from_str(line).unwrap();
        let [section, key] = ["Section", "Key"].map(|name| line[name].as_str().unwrap().to_owned());
        (section, key, line["Entry"].clone())
    });
    let entries: Vec<_> = lines.collect();
    let table = ShaderTable {
        shaders: section(&entries, "Shaders"),
        texture_groups: section(&entries, "TextureGroups"),
        texture_inputs: section(&entries, "TextureInputs"),
        blends: section(&entries, "Blends"),
        details: section(&entries, "Details"),
        magma: section(&entries, "Magma"),
        water: section(&entries, "Water"),
        fur: section(&entries, "Fur"),
        slots: section(&entries, "Slots"),
        metallic: section(&entries, "Metallic"),
        uv_sets: section(&entries, "UvSets"),
        emissive_masks: section(&entries, "EmissiveMasks"),
        paint: section(&entries, "Paint"),
        laser: section(&entries, "Laser"),
    };
    compare("made_up", ProjectType::Undefined, &table, &Inputs::made_up("made_up", &entries, &pools()));
}

#[test]
fn the_numbers_that_the_shaders_take() {
    use Customize::{BodyHair, Eye, EyePatch, EyeTint, FaceGen, Hair, HairTint, Shade, Skin};
    use Deformer::{Birds, DirectionalWave, Sway, Swing, Vat, VatFrame, VatLoop, WindBend, WindPivot};
    use Surface::{Fur, ReflectWater, Snow, Standard, Unlit, Water};

    fn numbers<T: std::fmt::Debug>(values: &[T], number: impl Fn(&T) -> u32) -> Value {
        values.iter().map(|value| (format!("{value:?}"), Value::from(number(value)))).collect()
    }

    let surfaces = [Standard, Unlit, Water, Fur, Snow, ReflectWater, Surface::Laser];
    let deformers = [
        Deformer::None,
        Vat,
        Sway,
        WindBend,
        WindPivot,
        VatLoop,
        Swing,
        Birds,
        DirectionalWave,
        VatFrame,
        Deformer::Laser,
    ];
    let blendings = [Blending::Opaque, Blending::Alpha, Blending::Add, Blending::Subtract, Blending::Multiply];
    let customize = [Hair, Skin, Eye, Shade, BodyHair, EyePatch, FaceGen, HairTint, EyeTint];
    let mut actual = json!({
        "Surface": numbers(&surfaces, |surface| *surface as u32),
        "Deformer": numbers(&deformers, |deformer| *deformer as u32),
        "Blending": numbers(&blendings, |blending| *blending as u32),
        "Customize": numbers(&customize, |mode| *mode as u32),
        "BlendMode": {
            "Edge": blend_mode::EDGE,
            "Alpha": blend_mode::ALPHA,
            "Add": blend_mode::ADD,
            "Subtract": blend_mode::SUBTRACT,
        },
        "Source": {
            "Extended": ResolvedBlend::SOURCE_EXTENDED,
            "DetailSecondUv": ResolvedBlend::SOURCE_DETAIL_SECOND_UV,
            "Facing": ResolvedBlend::SOURCE_FACING,
            "FacingShift": ResolvedBlend::SOURCE_FACING_SHIFT,
            "Add": ResolvedBlend::SOURCE_ADD,
            "AddShift": ResolvedBlend::SOURCE_ADD_SHIFT,
            "ScaleAlpha": ResolvedBlend::SOURCE_SCALE_ALPHA,
            "Mixed": ResolvedBlend::SOURCE_MIXED,
            "Scaled": ResolvedBlend::SOURCE_SCALED,
            "Bias": ResolvedBlend::SOURCE_BIAS,
            "Adjusted": ResolvedBlend::SOURCE_ADJUSTED,
        },
    });
    // The mode of paint materials, which no recipe of a character asks for
    actual["Customize"]["Paint"] = 10.into();
    assert_eq!(serde_json::from_str::<Value>(&text("numbers.json")).unwrap(), actual);
}

#[test]
fn the_tables_are_merged_as_in_csharp() {
    fn section<T: serde::Serialize>(sections: &mut BTreeMap<String, String>, name: &str, section: &HashMap<String, T>) {
        if !section.is_empty() {
            let value = serde_json::to_value(section).unwrap();
            sections.insert(name.to_owned(), format!("{} {}", section.len(), hash(&value)));
        }
    }

    let expected: BTreeMap<String, BTreeMap<String, String>> = serde_json::from_str(&text("tables.json")).unwrap();
    assert_eq!(expected.len(), ProjectType::GAMES.len());
    for game in ProjectType::GAMES {
        let table = shader_table(game);
        let mut sections = BTreeMap::new();
        section(&mut sections, "Shaders", &table.shaders);
        section(&mut sections, "TextureGroups", &table.texture_groups);
        section(&mut sections, "TextureInputs", &table.texture_inputs);
        section(&mut sections, "Blends", &table.blends);
        section(&mut sections, "Details", &table.details);
        section(&mut sections, "Magma", &table.magma);
        section(&mut sections, "Water", &table.water);
        section(&mut sections, "Fur", &table.fur);
        section(&mut sections, "Slots", &table.slots);
        section(&mut sections, "Metallic", &table.metallic);
        section(&mut sections, "UvSets", &table.uv_sets);
        section(&mut sections, "EmissiveMasks", &table.emissive_masks);
        section(&mut sections, "Paint", &table.paint);
        section(&mut sections, "Laser", &table.laser);
        assert_eq!(sections, expected[&game.to_string()], "{game}");
    }
}

#[test]
fn textures_of_a_material_nothing_is_known_about() {
    let pools = pools();
    let values: Value = serde_json::from_str(&text("values.json")).unwrap();
    let mut actual = Vec::new();
    for name in pools.textures.iter().map(|name| Some(name.as_str())).chain([None]) {
        for route in [route_text(None, name, None, false), route_text(None, name, name, true)] {
            if !actual.contains(&route) {
                actual.push(route);
            }
        }
    }
    assert_eq!(values["Routes"], Value::from(actual));
}

#[test]
fn the_texture_groups_of_a_metaparam() {
    let data = fs::read(fixture("test.metaparam")).unwrap();
    let expected: BTreeMap<usize, BTreeMap<i32, String>> = serde_json::from_str(&text("metaparam.json")).unwrap();
    for (length, groups) in expected {
        assert_eq!(read_texture_groups(&data[..length]), groups, "{length}");
    }
}

#[test]
fn the_features_and_the_wind() {
    let expected: Value = serde_json::from_str(&text("clock.json")).unwrap();
    assert_eq!(float(&expected["WindPeriod"]), MaterialClock::WIND_PERIOD);

    let features = expected["Features"].as_object().unwrap();
    assert_eq!(features.len(), 13);
    for (on, bits) in features {
        let settings = ViewportSettings {
            Viewport_Material_Wind: on == "Viewport_Material_Wind",
            Viewport_Material_Vertex_Animation: on == "Viewport_Material_Vertex_Animation",
            Viewport_Material_Sway: on == "Viewport_Material_Sway",
            Viewport_Material_Birds: on == "Viewport_Material_Birds",
            Viewport_Material_Layer_Blending: on == "Viewport_Material_Layer_Blending",
            Viewport_Material_Overlays: on == "Viewport_Material_Overlays",
            Viewport_Material_Magma: on == "Viewport_Material_Magma",
            Viewport_Material_Emissive: on == "Viewport_Material_Emissive",
            Viewport_Material_UV_Scroll: on == "Viewport_Material_UV_Scroll",
            Viewport_Material_Unlit: on == "Viewport_Material_Unlit",
            Viewport_Material_Water: on == "Viewport_Material_Water",
            Viewport_Material_Fur: on == "Viewport_Material_Fur",
            ..ViewportSettings::default()
        };
        let actual = [false, true].map(|is_game| MaterialFeatures::new(&settings, is_game).bits());
        assert_eq!(*bits, json!(actual), "{on}");
    }

    for line in expected["Winds"].as_array().unwrap() {
        let numbers: Vec<f32> = line.as_str().unwrap().split(' ').map(|number| number.parse().unwrap()).collect();
        let [direction, strength, expected @ ..] = &numbers[..] else {
            panic!("{line}");
        };
        let settings = ViewportSettings {
            Viewport_Wind_Direction: *direction,
            Viewport_Wind_Strength: *strength,
            ..ViewportSettings::default()
        };
        let wind = MaterialClock::wind(&settings);
        for (actual, expected) in [wind.x, wind.y, wind.z, wind.w].into_iter().zip(expected) {
            // Each system has its own sine, whose last bit can differ
            let same = actual == *expected || (actual.is_nan() && expected.is_nan());
            assert!(same || (actual - expected).abs() <= f32::EPSILON, "{line}: {wind:?}");
        }
    }
}
