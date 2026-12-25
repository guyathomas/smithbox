//! Compares the materials of models with what the C# makes of the same ones (tauri/parity-app/Generators/RendererFlverMaterials.cs).
//! The MTDs and MATBINs are the made-up ones of `sb-resources`, made from the shipped tables.
//!
//! The fixtures have hashes, and the whole form of a few. When a hash differs, run the generator and this with
//! `SMITHBOX_FULL_FORMS` set to a folder to see how.

#[path = "../../sb-resources/tests/inputs/mod.rs"]
#[allow(dead_code)]
mod inputs;

use std::collections::HashMap;
use std::fmt::Write;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use inputs::{fnv, mtd_value, Inputs, Material, Pools, Source, SplitMix};
use sb_assets::{mtd, Matbin, Mtd};
use sb_contract::ProjectType::{self, AC6, BB, DB, DES, DS1R, ER, SDT};
use sb_render::flver_geometry::VertexFormat;
use sb_render::flver_materials::{
    is_character_model, FlverMaterial, FlverShader, MaterialOptions, MaterialSource, MaterialTexture as Place,
    SourceTexture, TextureIndex, ENTRY_SIZE,
};
use sb_resources::material_definitions::{route, shader_table, MaterialDefinition, ShaderTable, TextureUse};
use sb_settings::{Assets, ViewportSettings};
use serde::de::DeserializeOwned;
use serde_json::Value;

const MADE_UP_GAMES: [ProjectType; 7] = [ER, BB, AC6, DS1R, SDT, DB, DES];
const NAMES: [&str; 6] = ["", "#11#Hair01", "Body_Hairy", "m30_00_low_hall", "#1x", "Cloth"];
const SCALES: [f32; 6] = [0.0, 1.0, 2.0, 0.5, f32::NAN, -1.5];
const PLACES: [(&str, &str); 3] = [
    ("c1234", "chr/c1234.chrbnd.dcx"),
    ("wp_a_0100", "parts/wp_a_0100.partsbnd.dcx"),
    ("m10_00_00_00_000000", "map/m10_00_00_00/m10_00_00_00_000000.mapbnd.dcx"),
];
/// How many ways to fill in a shader's material are compared at most
const VARIANTS: usize = 40;

fn text(package: &str, name: &str) -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(package).join("tests/fixtures");
    fs::read_to_string(folder.join(name)).unwrap()
}

/// The places in the order of the C#
fn slots() -> Vec<Place> {
    let layers = |first: u8, count: u8, place: fn(u8) -> Place| (first..first + count).map(place);
    let mut slots = Vec::new();
    for place in [Place::Albedo, Place::Normal, Place::Specular, Place::Shininess] {
        slots.extend(layers(0, 2, place));
    }
    slots.push(Place::BlendMask);
    for place in [Place::Albedo, Place::Normal, Place::Specular, Place::Shininess] {
        slots.extend(layers(2, 2, place));
    }
    slots.extend([Place::Emissive, Place::DetailMask, Place::DetailAlbedo, Place::DetailNormal, Place::Magma]);
    slots.extend([Place::VatPosition, Place::VatNormal, Place::Lightmap]);
    slots.extend(layers(0, 3, Place::LayerDetailMask));
    slots.extend(layers(0, 4, Place::StackAlbedo));
    slots.extend(layers(0, 4, Place::StackNormal));
    slots.extend([
        Place::StackWeight,
        Place::StackAlbedo(Place::STACK_BACK),
        Place::StackNormal(Place::STACK_BACK),
        Place::CustomizeMask,
        Place::CustomizeSecond,
        Place::MakeupMask(0),
        Place::MakeupMask(1),
        Place::Decal,
        Place::DecalMask,
        Place::Burn,
        Place::BurnNormal,
        Place::PaintMask,
        Place::PaintCamo,
        Place::PaintBase,
        Place::PaintBaseNormal,
    ]);
    slots.extend(layers(0, 4, Place::PaintLayerAlbedo));
    slots.extend(layers(0, 4, Place::PaintLayerNormal));
    slots.extend(layers(0, 7, Place::Laser));
    slots
}

fn as_mtd(matbin: Matbin) -> Mtd {
    let textures = matbin.samplers.into_iter().enumerate().map(|(i, sampler)| mtd::Texture {
        r#type: sampler.r#type,
        path: sampler.path,
        uv_number: i as i32 % 5,
        ..Default::default()
    });
    let params = matbin.params.into_iter().map(|p| mtd::Param { name: p.name, value: mtd_value(p.value) });
    Mtd {
        shader_path: matbin.shader_path,
        params: params.collect(),
        textures: textures.collect(),
        ..Default::default()
    }
}

fn definition(input: &Material, options: &MaterialOptions, table: &ShaderTable) -> MaterialDefinition {
    let mut mtd = match &input.source {
        Source::Matbin(matbin) if options.profile.has_matbins => {
            return MaterialDefinition::from_matbin(&input.name, matbin, table);
        }
        // Games without MATBINs never have one
        Source::Matbin(matbin) => as_mtd(matbin.clone()),
        Source::Mtd(mtd) => mtd.clone(),
    };
    for texture in &mut mtd.textures {
        texture.extended = !texture.path.is_empty();
    }
    MaterialDefinition::from_mtd(&input.name, &mtd, table, options.profile.game)
}

/// Those that the C# takes for an opacity by their name when it reads a whole model, though they are for something else. It does not when it
/// reads a file for a map.
fn is_wrong_opacity(definition: Option<&MaterialDefinition>, r#type: Option<&str>) -> bool {
    let is_named = r#type.is_some_and(|name| name.to_ascii_lowercase().contains("opacitytexture1"));
    let route = route(definition, r#type, None, false);
    is_named && (route.r#use != TextureUse::Opacity || route.loaded_elsewhere)
}

fn form(mut random: SplitMix, game: Option<ProjectType>, table: &ShaderTable, input: &Material) -> String {
    let game = game.unwrap_or_else(|| MADE_UP_GAMES[random.below(MADE_UP_GAMES.len())]);
    let mut options = MaterialOptions::new(game, &ViewportSettings::default());
    let definition = (random.below(24) != 0).then(|| Arc::new(definition(input, &options, table)));

    let mut textures: Vec<(_, String, _)> = Vec::new();
    for r#type in &input.routed_types {
        if (r#type.is_none() && game != DES) || random.below(8) == 0 {
            continue;
        }
        if is_wrong_opacity(definition.as_deref(), r#type.as_deref()) {
            continue;
        }
        let path = match random.below(4) {
            0 => String::new(),
            1 => "dummy128.tga".to_owned(),
            _ => format!(r"N:\FLVER\Tex_{}.tga", textures.len()),
        };
        let scale = if random.below(3) == 0 { [0; 2].map(|_| SCALES[random.below(SCALES.len())]) } else { [1.0; 2] };
        // Models of Demon's Souls have no scales
        textures.push((r#type.as_deref(), path, if game == DES { [1.0; 2] } else { scale }));
    }
    let name = NAMES[random.below(NAMES.len())];
    options.has_lightmaps = random.below(2) == 0;
    options.has_textures = random.below(16) != 0;
    let (model, container) = PLACES[random.below(PLACES.len())];
    options.is_character = is_character_model(model, [container]);
    options.uv_scale = if random.below(2) == 0 && game != DES { 1024.0 } else { 2048.0 };
    options.fades = random.below(2) == 0 && game != DES;
    let intensity = [None, Some(0.5), Some(2.0), None][random.below(4)];
    let mtd = format!("N:/SPRJ/{}.mtd", input.name);
    let source = MaterialSource {
        name: Some(name),
        mtd: &mtd,
        textures: textures
            .iter()
            .map(|(r#type, path, scale)| SourceTexture { r#type: *r#type, path, scale: *scale })
            .collect(),
        blend_mask_intensity: intensity.filter(|_| game != DES),
    };
    describe(&FlverMaterial::new(&source, definition, &options))
}

fn bits(value: f32) -> String {
    if value.is_nan() {
        "NaN".to_owned()
    } else {
        format!("{:08x}", value.to_bits())
    }
}

fn title(value: bool) -> &'static str {
    if value {
        "True"
    } else {
        "False"
    }
}

/// The half-size float in the lower bits
fn half(word: u32) -> u32 {
    if word & 0x7C00 == 0x7C00 && word & 0x3FF != 0 {
        0x7E00
    } else {
        word & 0xFFFF
    }
}

fn words(record: &[u8]) -> String {
    assert_eq!(record.len() as u64 % ENTRY_SIZE, 0);
    let words = record.as_chunks().0.iter().map(|word| u32::from_le_bytes(*word));
    // Which NaN it is differs between processors
    let words = words.map(|word| {
        if f32::from_bits(word).is_nan() {
            "NaN".to_owned()
        } else {
            format!("{:x}", half(word) | half(word >> 16) << 16)
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

fn describe(material: &FlverMaterial) -> String {
    let shader = match material.shader {
        FlverShader::Simple => "SimpleFlver",
        FlverShader::Standard => "FlverShader",
        FlverShader::Blend => "FlverShader_blend",
        FlverShader::BlendMask => "FlverShader_blendmask",
        FlverShader::BlendUv3 => "FlverShader_blend_uv3",
        FlverShader::BlendMaskUv3 => "FlverShader_blendmask_uv3",
        FlverShader::Deform => "FlverShader_deform",
        FlverShader::DeformBlend => "FlverShader_deform_blend",
    };
    let needs = &material.needs;
    let layout = match needs.format {
        VertexFormat::Sky => "LayoutSky",
        VertexFormat::Standard => "LayoutStandard",
        VertexFormat::Uv2 => "LayoutUV2",
        VertexFormat::Uv3 => "LayoutUV3",
        VertexFormat::Deform => "LayoutDeform",
        other => panic!("no material has {other:?}"),
    };
    // 17 is the only one with a fraction
    let constants = material.constants.iter().map(|(id, value)| match id {
        17 => format!("{id}={}", bits(value as f32)),
        _ => format!("{id}={value}"),
    });
    let slots = slots();
    let slot = |place| slots.iter().position(|other| *other == place);
    let mut textures: Vec<_> = material.textures().map(|(place, name)| (slot(place).unwrap(), name)).collect();
    textures.sort_unstable();
    let empty = material.record(|_| None);
    let loaded = material.record(|place| {
        // A face is only known at run time
        let slot = slot(place)?;
        let is_there = textures.iter().any(|(other, _)| *other == slot);
        is_there.then_some(TextureIndex { index: 100 + slot as u16, is_srgb: slot % 2 == 1 })
    });
    assert_eq!(empty.len(), loaded.len());

    let mut form = String::new();
    let mask = material.mask.map_or(-1, i32::from);
    let [first, second] = needs.blend_tex_coords;
    let fade = needs.fade_uv.map_or(-1, |uv| uv as i32);
    writeln!(form, "shader: {shader} {layout}").unwrap();
    writeln!(form, "constants: {}", constants.collect::<Vec<_>>().join(" ")).unwrap();
    writeln!(form, "model: {mask} {} {}", title(material.is_body_hair), title(material.has_low_detail_name)).unwrap();
    writeln!(
        form,
        "drawing: {:?} {} {} {}",
        material.blending,
        title(material.depth_write),
        title(material.is_decal),
        title(material.uses_lightmap())
    )
    .unwrap();
    let is_plain = material.shader == FlverShader::Simple;
    writeln!(form, "glow: {}", title(!is_plain && material.may_glow())).unwrap();
    let kinds = [needs.reads_vertex_color, needs.has_animation_column, needs.is_laser].map(title).join(" ");
    let needed = if is_plain {
        "none".to_owned()
    } else {
        let reach = bits(needs.reach);
        format!("{} {} {fade} {} {kinds} {reach}", needs.max_uv_sets, needs.third_uv, first | second << 8)
    };
    writeln!(form, "needs: {needed}").unwrap();
    let textures: Vec<_> = textures.iter().map(|(slot, name)| format!("{slot}={name}")).collect();
    writeln!(form, "textures: {}", textures.join(" ")).unwrap();
    writeln!(form, "empty: {}", if is_plain { String::new() } else { words(&empty) }).unwrap();
    write!(form, "loaded: {}", if is_plain { String::new() } else { words(&loaded) }).unwrap();
    form
}

/// A key and nine lines for each
fn whole_forms(name: &str) -> HashMap<String, String> {
    let all = std::env::var_os("SMITHBOX_FULL_FORMS").map(|folder| Path::new(&folder).join(format!("{name}.txt")));
    let text =
        all.map_or_else(|| text("sb-render", "flver_materials/full.txt"), |path| fs::read_to_string(path).unwrap());
    let lines: Vec<_> = text.lines().collect();
    lines.chunks(10).map(|lines| (lines[0].to_owned(), lines[1..].join("\n"))).collect()
}

fn difference(expected: &str, actual: &str) -> Option<String> {
    let (expected, actual) = expected.lines().zip(actual.lines()).find(|(expected, actual)| expected != actual)?;
    let mut words = expected.split(' ').zip(actual.split(' ')).enumerate();
    let place = words.find(|(_, (expected, actual))| expected != actual);
    let line = expected.split(':').next().unwrap();
    Some(match place {
        // The first word is the line's name
        Some((i, (expected, actual))) => {
            let (entry, word) = ((i - 1) / 12, (i - 1) % 12);
            format!("{line}, word {} (entry {entry}, {word}): {expected} in C#, {actual} here", i - 1)
        }
        None => format!("{line}: {expected}\n{actual}"),
    })
}

/// The C runtime of macOS rounds some powers of colours in another way, which changes the hash of a material here and there.
fn is_same(expected: &str, actual: &str) -> bool {
    let pairs = || expected.split(' ').zip(actual.split(' '));
    let is_near = || expected.len() == actual.len() && pairs().filter(|(a, b)| a != b).count() == 1;
    expected == actual || (cfg!(target_os = "macos") && is_near())
}

fn compare(name: &str, game: Option<ProjectType>, table: &ShaderTable, inputs: &Inputs) {
    let whole = whole_forms(name);
    let expected = text("sb-render", &format!("flver_materials/{name}.txt"));
    let mut expected = expected.lines();
    let mut failures = Vec::new();
    for (key, (shader, permutation)) in inputs.keys() {
        let mut hashes = Vec::new();
        for variant in 0..inputs.variants(&shader).min(VARIANTS) {
            let own = format!("{name} {key} {variant}");
            let random = SplitMix::new(&format!("flver|{own}"));
            let form = form(random, game, table, &inputs.material(&shader, permutation, variant));
            let difference = whole.get(&own).and_then(|whole| difference(whole, &form));
            failures.extend(difference.map(|difference| format!("{own}: {difference}")));
            hashes.push(format!("{:06x}", fnv(&form) >> 40));
        }
        let actual = format!("{key} {}", hashes.join(" "));
        let expected = expected.next().unwrap_or_default();
        if !is_same(expected, &actual) {
            failures.push(format!("{expected}\n{actual}"));
        }
    }
    assert_eq!(expected.next(), None);
    let shown = failures.len().min(20);
    assert!(failures.is_empty(), "{name}: {} differences\n{}", failures.len(), failures[..shown].join("\n"));
}

fn compare_shipped(game: ProjectType) {
    let pools: Pools = serde_json::from_str(&text("sb-resources", "material_definitions/inputs.json")).unwrap();
    let name = game.to_string();
    let inputs = Inputs::shipped(&Assets::path("Material Definitions"), &name, &pools);
    compare(&name, Some(game), shader_table(game), &inputs);
}

#[test]
fn the_materials_of_armored_core() {
    compare_shipped(AC6);
}

#[test]
fn the_materials_of_elden_ring() {
    compare_shipped(ER);
}

#[test]
fn the_materials_of_nightreign() {
    compare_shipped(ProjectType::NR);
}

#[test]
fn the_materials_of_the_other_games() {
    use ProjectType::{DB_NT, DS1, DS2, DS2S, DS3};
    [DES, DS1, DS1R, DS2, DS2S, DS3, BB, SDT, DB_NT, DB].into_iter().for_each(compare_shipped);
}

#[test]
fn the_materials_of_made_up_tables() {
    fn section<T: DeserializeOwned>(entries: &[(String, String, Value)], name: &str) -> HashMap<String, T> {
        let own = entries.iter().filter(|(section, ..)| section == name);
        own.map(|(_, key, entry)| (key.clone(), serde_json::from_value(entry.clone()).unwrap())).collect()
    }
    let lines = text("sb-resources", "material_definitions/made_up.jsonl");
    let lines = lines.lines().map(|line| {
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
    let pools: Pools = serde_json::from_str(&text("sb-resources", "material_definitions/inputs.json")).unwrap();
    compare("made_up", None, &table, &Inputs::made_up("made_up", &entries, &pools));
}
