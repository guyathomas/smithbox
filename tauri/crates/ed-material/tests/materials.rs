//! Materials without a project, against what C# says of the same ones. The fixtures are made by
//! `parity-app/Generators/VisualMaterialCore.cs`.

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use common::{entry_signature, fixture, from_base64, hash, read, signature, template_text, value_text};
use ed_material::material::*;
use ed_material::scans::texture_name;
use sb_assets::matbin;
use sb_contract::{ProjectType, Shared};
use sb_resources::material_definitions::shader_table;
use sb_settings::Localization;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Materials {
    materials: Vec<MaterialCase>,
    set: String,
    queries: Vec<QueryCase>,
    edits: Vec<EditCase>,
    paths: Vec<[Option<String>; 4]>,
    json: Vec<JsonCase>,
    templates: Vec<TemplateCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MaterialCase {
    key: String,
    data: String,
    rewritten: String,
    signature: String,
    json: Option<String>,
    findings: Vec<String>,
    kinds: u32,
    entries: Vec<Option<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct QueryCase {
    material: String,
    shader: String,
    entry: String,
    value: String,
    path: String,
    comparison: String,
    exact: bool,
    has_any: bool,
    matches_entries: bool,
    found: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EditCase {
    r#type: String,
    value: String,
    shown: String,
    operation: String,
    input: String,
    result: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct JsonCase {
    text: String,
    is_material: bool,
    kind: Option<String>,
    name: Option<String>,
    error: Option<String>,
    signature: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TemplateCase {
    data: String,
    missing: Vec<String>,
}

fn materials() -> Materials {
    fixture("materials.json")
}

/// The JSON of C# has the line ends of the system.
fn unix(text: Option<String>) -> Option<String> {
    text.map(|text| text.replace("\r\n", "\n"))
}

#[test]
fn materials_are_read_and_written_as_in_csharp() {
    for case in materials().materials {
        let material = read(&from_base64(&case.data));
        assert_eq!(signature(&material), case.signature);
        assert_eq!(material.write().unwrap(), from_base64(&case.rewritten), "{}", case.signature);
        assert!(material.is_same(&read(&from_base64(&case.rewritten))));
    }
}

#[test]
fn a_difference_in_any_field_is_one() {
    let cases: Vec<_> = materials().materials.iter().map(|case| read(&from_base64(&case.data))).collect();
    for (a, first) in cases.iter().enumerate() {
        for (b, second) in cases.iter().enumerate() {
            assert_eq!(first.is_same(second), signature(first) == signature(second), "{a} and {b}");
            for (_, _, one) in first.entries() {
                for (_, _, other) in second.entries() {
                    let is_same = entry_signature(one) == entry_signature(other);
                    assert_eq!(one.is_same(other), is_same, "{} and {}", entry_signature(one), entry_signature(other));
                }
            }
        }
    }
}

#[test]
fn checks_and_kinds_are_those_of_csharp() {
    for case in materials().materials {
        let material = read(&from_base64(&case.data));
        let findings = check(&material).into_iter().map(|finding| {
            let head = [format!("{:?}", finding.severity), finding.code.to_owned(), finding.target];
            head.into_iter().chain(finding.args).collect::<Vec<_>>().join("|")
        });
        assert_eq!(findings.collect::<Vec<_>>(), case.findings, "{}", case.signature);
        assert_eq!(MaterialKinds::of(&case.key, &material).0, case.kinds, "{} {}", case.key, case.signature);
    }
}

#[test]
fn json_is_written_as_in_csharp() {
    let cases = materials();
    let mut set = Vec::new();
    for (index, case) in cases.materials.iter().enumerate() {
        let material = read(&from_base64(&case.data));
        let json = MaterialJson::new(short_name(&case.key), &material);
        assert_eq!(unix(json.to_text()), case.json);
        let entries: Vec<_> = material.entries().map(|(.., entry)| unix(EntryJson::new(entry).to_text())).collect();
        assert_eq!(entries, case.entries);
        for ((.., entry), text) in material.entries().zip(&case.entries) {
            let Some(text) = text else { continue };
            let back = EntryJson::from_text(text).unwrap().to_entry().unwrap();
            // JSON has no key: it is that of the name
            let (own, expected) = entry.keys().unwrap_or_default();
            assert_eq!(back.as_ref().is_same(entry), own == expected, "{text}");
        }
        if index < 2 {
            set.push(SetEntryJson {
                binder: format!("/material/all{index}.matbinbnd.dcx"),
                key: [r"N:\GR\data\INTERROOT_win64\material\matbin\M[Mb1]_Rock.matbin", "N:/x/P_Metal[DSB]_e.mtd"]
                    [index]
                    .to_owned(),
                material: Some(MaterialJson::new("名", &material)),
            });
        }
    }
    assert_eq!(unix(SetJson::new(set).to_text()).unwrap(), cases.set);
    let set = SetJson::from_text(&cases.set).unwrap();
    assert_eq!(unix(set.to_text()).unwrap(), cases.set);
    assert!(SetJson::from_text(cases.materials[0].json.as_ref().unwrap()).is_none());
}

#[test]
fn json_is_read_as_in_csharp() {
    let cases = materials().json;
    assert!(cases.iter().any(|case| case.error.is_some()));
    for case in cases {
        let json = MaterialJson::from_text(&case.text);
        assert_eq!(json.is_some(), case.is_material, "{}", case.text);
        let Some(json) = json else { continue };
        assert_eq!(json.kind, case.kind.unwrap_or_default(), "{}", case.text);
        assert_eq!(json.name, case.name.unwrap_or_default(), "{}", case.text);
        match json.to_material() {
            Ok(material) => assert_eq!(Some(signature(&material)), case.signature, "{}", case.text),
            // C# throws where a list has a null, and says nothing of a wrong kind
            Err(error) => assert!(
                case.signature.is_none()
                    && case.error.is_none_or(|expected| expected == error || expected.starts_with('!')),
                "{error}: {}",
                case.text
            ),
        }
    }
}

#[test]
fn searches_find_what_they_find_in_csharp() {
    let cases = materials();
    let materials: Vec<_> = cases.materials.iter().map(|case| read(&from_base64(&case.data))).collect();
    for case in cases.queries {
        let query = MaterialQuery {
            material: case.material,
            shader: case.shader,
            entry: case.entry,
            value: case.value,
            path: case.path,
            comparison: match case.comparison.as_str() {
                "Contains" => Comparison::Contains,
                "Equals" => Comparison::Equals,
                "LessThan" => Comparison::LessThan,
                "GreaterThan" => Comparison::GreaterThan,
                other => panic!("{other}"),
            },
            exact: case.exact,
        };
        assert_eq!((query.has_any(), query.matches_entries()), (case.has_any, case.matches_entries), "{query:?}");
        let mut found = Vec::new();
        for (index, material) in materials.iter().enumerate() {
            if query.matches_material("c4800_Body", material) {
                found.push(index.to_string());
                let entries = material.entries().enumerate().filter(|(_, (.., entry))| query.matches_entry(*entry));
                found.extend(entries.map(|(at, _)| format!("{index}:{at}")));
            }
        }
        assert_eq!(found, case.found, "{query:?}");
    }
}

#[test]
fn values_and_paths_are_edited_as_in_csharp() {
    let cases = materials();
    assert!(
        cases.edits.iter().any(|case| case.result.is_none()) && cases.edits.iter().any(|case| case.result.is_some())
    );
    for case in cases.edits {
        let ty = ValueType::parse(&case.r#type, MaterialSource::Matbin).unwrap();
        let floats = || case.value.split(',').map(|part| part.parse::<f32>().unwrap()).collect();
        let value = match ty {
            ValueType::Bool => Value::Bool(case.value == "True"),
            ValueType::Int | ValueType::Int2 => {
                Value::Ints(case.value.split(',').map(|part| part.parse().unwrap()).collect())
            }
            _ => Value::Floats(floats()),
        };
        assert_eq!(value.value_type(), Some(ty));
        assert_eq!(value.text(), case.shown);
        let operation = match case.operation.as_str() {
            "Set" => ValueOperation::Set,
            "Multiply" => ValueOperation::Multiply,
            "Add" => ValueOperation::Add,
            other => panic!("{other}"),
        };
        let result = value.apply(operation, &case.input).map(|value| value_text(&value));
        assert_eq!(result, case.result, "{value:?} {operation:?} {:?}", case.input);
    }
    for [path, find, replace, result] in cases.paths {
        let [path, find, replace] = [path, find, replace].map(Option::unwrap);
        assert_eq!(replace_in_path(&path, &find, &replace), result, "{path} {find} {replace}");
    }
}

#[test]
fn templates_are_those_of_csharp() {
    let cases = materials().templates;
    let materials: Vec<_> = cases.iter().map(|case| Arc::new(read(&from_base64(&case.data)))).collect();
    let templates = Templates::new(&materials);
    for (case, material) in cases.iter().zip(&materials) {
        let missing = templates.missing(material);
        let missing: Vec<_> = missing.iter().map(|entry| template_text(entry.list, &entry.entry)).collect();
        assert_eq!(missing, case.missing);
        for found in templates.missing(material) {
            let entry = found.entry.as_ref();
            assert!(entry.keys().is_none_or(|(own, expected)| own == expected));
            assert!(found.list != EntryList::Samplers || entry.path() == Some(""));
        }
    }
    assert!(cases.iter().any(|case| !case.missing.is_empty()));
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Names {
    keys: Vec<KeyCase>,
    paths: Vec<[String; 4]>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct KeyCase {
    text: String,
    key: u32,
}

#[test]
fn names_and_keys_are_those_of_csharp() {
    let names: Names = fixture("names.json");
    for case in names.keys {
        assert_eq!(key_of(&case.text), case.key, "{}", case.text);
    }
    for [path, short, renamed, texture] in names.paths {
        assert_eq!(short_name(&path), short, "{path}");
        assert_eq!(with_short_name(&path, "new"), renamed, "{path}");
        assert_eq!(texture_name(&path), texture, "{path}");
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Shaders {
    games: BTreeMap<String, GameCase>,
    shown: Vec<ShownCase>,
    numbers: Vec<[String; 2]>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct GameCase {
    shaders: usize,
    hashes: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ShownCase {
    game: String,
    data: String,
    slots: Vec<Slot>,
    uses: Vec<Vec<String>>,
}

/// Its number, sampler, UV group, tiling, UV set and uses.
type Slot = (i32, Option<String>, Option<String>, Option<String>, Option<String>, String);

fn game(name: &str) -> ProjectType {
    ProjectType::GAMES.into_iter().find(|game| game.to_string() == name).unwrap()
}

#[test]
fn every_shader_of_the_tables_is_known_as_in_csharp() {
    let cases: Shaders = fixture("shaders.json");
    for (name, case) in cases.games {
        let table = shader_table(game(&name));
        let mut known: Vec<(Vec<u16>, i32, String)> = Vec::new();
        let mut add = |key: &str| {
            let (shader, permutation) = key.split_once('@').unwrap_or((key, "0"));
            let order: Vec<_> = shader.encode_utf16().collect();
            known.push((order.clone(), permutation.parse().unwrap(), shader.to_owned()));
            if key.contains('@') {
                known.push((order, 7, shader.to_owned()));
            }
        };
        table.shaders.keys().for_each(|key| add(key));
        table.texture_groups.keys().for_each(|key| add(key));
        table.texture_inputs.keys().for_each(|key| add(key));
        table.blends.keys().for_each(|key| add(key));
        table.details.keys().for_each(|key| add(key));
        table.magma.keys().for_each(|key| add(key));
        table.water.keys().for_each(|key| add(key));
        table.fur.keys().for_each(|key| add(key));
        table.metallic.keys().for_each(|key| add(key));
        table.uv_sets.keys().for_each(|key| add(key));
        table.emissive_masks.keys().for_each(|key| add(key));
        known.sort();
        known.dedup();
        assert_eq!(known.len(), case.shaders, "{name}");

        let dumps: Vec<_> =
            known.iter().map(|(_, permutation, shader)| dump(&ShaderInfo::new(shader, *permutation, table))).collect();
        for (group, expected) in dumps.chunks(50).zip(case.hashes) {
            let text = group.concat();
            assert_eq!(hash(text.encode_utf16()), expected, "{name}\n{text}");
        }
    }
}

fn dump(info: &ShaderInfo) -> String {
    let uses = |uses: &[ShaderUse]| {
        let slot = |of: &ShaderUse| of.slot.map(|slot| slot.to_string()).unwrap_or_default();
        uses.iter().map(|of| format!("{} {} {}", of.section, of.detail, slot(of))).collect::<Vec<_>>().join("; ")
    };
    let is_known = if info.is_known { "True" } else { "False" };
    let mut text = format!("{} {is_known} {:?}\n", info.name, info.deformer);
    text.extend(info.params.values().map(|(name, of)| format!("{name}: {}\n", uses(of))));
    text.extend(info.slots.iter().map(|(slot, of)| format!("{slot}: {}\n", uses(of))));
    text.extend(info.groups.iter().map(|(slot, group)| format!("{slot} {group}\n")));
    text.extend(info.uv_sets.iter().map(|(slot, set)| format!("{slot} set {set}\n")));
    text
}

#[test]
fn slots_and_uses_are_shown_as_in_csharp() {
    let shared = Shared::default();
    sb_settings::load_from(&shared, &std::env::temp_dir().join("ed-material-no-settings"));
    let words = shared.get::<Localization>();
    let cases: Shaders = fixture("shaders.json");
    assert!(cases.shown.iter().flat_map(|case| &case.slots).any(|slot| slot.3.is_some()));
    for case in cases.shown {
        let material = read(&from_base64(&case.data));
        let info = ShaderInfo::of(&material, shader_table(game(&case.game)));
        let slots: Vec<_> = info.slots(&material, &words);
        assert_eq!(slots.len(), case.slots.len(), "{}", info.name);
        for (slot, expected) in slots.into_iter().zip(case.slots) {
            let own = |text: Option<&str>| text.map(str::to_owned);
            let texts = (own(slot.sampler), own(slot.group), slot.tiling, own(slot.uv_set));
            let slot = (slot.slot, texts.0, texts.1, texts.2, texts.3, slot.uses.join("; "));
            assert_eq!(slot, expected, "{}", info.name);
        }
        let uses = |entry| info.uses(entry).iter().map(|of| of.text(&info, &words)).collect::<Vec<_>>();
        assert_eq!(material.entries().map(|(.., entry)| uses(entry)).collect::<Vec<_>>(), case.uses, "{}", info.name);
    }
}

/// Only a tiling is shown with three decimals.
#[test]
fn a_tiling_has_three_decimals() {
    let shared = Shared::default();
    let cases: Shaders = fixture("shaders.json");
    let table = sb_resources::material_definitions::ShaderTable {
        texture_groups: [("S".to_owned(), [(3, "group_1".to_owned())].into())].into(),
        ..Default::default()
    };
    for [bits, expected] in cases.numbers {
        let value = f32::from_bits(bits.parse().unwrap());
        let param = matbin::Param {
            name: tiling_param("group_1"),
            value: matbin::ParamValue::Float2([value, 1.0]),
            ..matbin::Param::default()
        };
        let material = Material::Matbin(sb_assets::Matbin {
            shader_path: r"N:\S.spx".to_owned(),
            params: vec![param],
            ..Default::default()
        });
        let info = ShaderInfo::of(&material, &table);
        let slots = info.slots(&material, &shared.get::<Localization>());
        assert_eq!(slots[0].tiling, Some(format!("{expected}, 1")));
        assert_eq!(info.uses_of_param("group_1_CommonUV-UVParam")[0].detail, "3");
    }
}
