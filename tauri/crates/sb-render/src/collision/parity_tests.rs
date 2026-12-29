//! Against `RendererCollision.cs`

use std::path::Path;

use serde_json::Value;

use super::*;
use crate::parity_pictures::{is, number, whole};

const TEST_FILES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/collision");

fn read(path: impl AsRef<Path>) -> Vec<u8> {
    std::fs::read(path.as_ref()).unwrap_or_else(|error| panic!("{}: {error}", path.as_ref().display()))
}

fn numbers(value: &Value) -> Vec<f32> {
    value.as_array().unwrap().iter().map(number).collect()
}

fn game_of(case: &Value) -> ProjectType {
    let name = case["Game"].as_str().unwrap();
    name.parse().unwrap()
}

fn setting(color: &Value) -> sb_settings::settings::Vector3 {
    let [x, y, z] = numbers(color)[..] else { panic!("{color}") };
    sb_settings::settings::Vector3 { x, y, z }
}

/// The kinds of collision with colours of their own, and what each game's files have
#[test]
fn meshes() {
    let data = read(format!("{TEST_FILES}/data.bin"));
    let bytes = |range: &Value| {
        let [start, length] = [&range[0], &range[1]].map(|v| whole(v) as usize);
        &data[start..start + length]
    };
    let cases = String::from_utf8(read(format!("{TEST_FILES}/cases.jsonl"))).unwrap();
    let mut kinds = [0; 3];
    for case in cases.lines().map(|line| serde_json::from_str::<Value>(line).unwrap()) {
        let file = case["File"].as_str().unwrap();
        let name = format!("{file} {} {}", case["Entry"], case["Container"]);
        let game = game_of(&case);
        let [base, high, fall, connect, navmesh, gate] = [0, 1, 2, 3, 4, 5].map(|i| setting(&case["Colors"][i]));
        let settings = ViewportSettings {
            Viewport_Collision_Color: base,
            Viewport_High_Collision_Color: high,
            Viewport_FallProtection_Collision_Color: fall,
            Viewport_Connect_Collision_Color: connect,
            Viewport_Navmesh_Color: navmesh,
            Viewport_Navmesh_Gate_Color: gate,
            ..Default::default()
        };

        let file = read(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(file));
        let document =
            || HavokDocument::read(&file, HavokProfile::from_game(&game.to_string()).unwrap(), None).unwrap();
        let ours: Vec<_> = match case["Kind"].as_str().unwrap() {
            "Collision" => {
                kinds[0] += 1;
                let entry = case["Entry"].as_str().unwrap().rsplit(['\\', '/']).next().unwrap();
                let container = case["Container"].as_str().unwrap();
                let color = collision_color(&settings, entry, container, is(&case["Connect"]));
                collision_surfaces(&document(), color).map(|mesh| mesh.packed()).collect()
            }
            "Navmesh" => {
                kinds[1] += 1;
                let doc = document();
                let surfaces = navmesh_surfaces(&doc, game, &settings).unwrap();
                let mut meshes: Vec<_> = surfaces.iter().map(Surface::packed).collect();
                let (points, indices) = cost_graph(&doc).unwrap();
                if !points.is_empty() {
                    meshes.push(crate::mesh_proxies::line_data(&points, &indices, COST_GRAPH_COLOR));
                }
                meshes
            }
            _ => {
                kinds[2] += 1;
                let nvm = Nvm::read_from(&mut Reader::new(false, &file)).unwrap();
                vec![Surface::nvm(&nvm, &settings).unwrap().packed()]
            }
        };

        let mut theirs = case["Meshes"].as_array().unwrap().clone();
        if !case["Graph"].is_null() {
            theirs.push(case["Graph"].clone());
        }
        assert_eq!(ours.len(), theirs.len(), "{name}");
        for (i, ((vertices, indices, _), expected)) in ours.iter().zip(&theirs).enumerate() {
            for (field, data) in [("Vertices", vertices), ("Indices", indices)] {
                let reference = bytes(&expected[field]);
                assert_eq!(data.len(), reference.len(), "{name} mesh {i} {field}");
                if let Some(at) = data.iter().zip(reference).position(|(a, b)| a != b) {
                    panic!("{name} mesh {i} {field} byte {at}, got {} expected {}", data[at], reference[at]);
                }
            }
        }
        // Those of the C# are only around the cost graph, if there is one
        let around = if case["Graph"].is_null() {
            ours.iter()
                .filter(|(_, indices, _)| !indices.is_empty())
                .map(|(_, _, bounds)| *bounds)
                .reduce(BoundingBox::combine)
                .unwrap_or_default()
        } else {
            ours.last().unwrap().2
        };
        let (a, b) = (around.min, around.max);
        assert_eq!([a.x, a.y, a.z, b.x, b.y, b.z][..], numbers(&case["Bounds"]), "{name}");
    }
    assert_eq!(kinds, [17, 10, 3]);
}

#[test]
fn hit_filters() {
    let cases: Value = serde_json::from_slice(&read(format!("{TEST_FILES}/hit_filters.json"))).unwrap();
    let mut see_through = 0;
    for case in cases.as_array().unwrap() {
        let game = game_of(case);
        let mut settings = ViewportSettings {
            Viewport_Collision_Color: setting(&case["Base"]),
            Viewport_Collision_Opacity: number(&case["Opacity"]),
            Viewport_Collision_Color_By_Hit_Filter: is(&case["ByHitFilter"]),
            ..Default::default()
        };
        for (key, color) in case["Set"].as_object().unwrap() {
            let [x, y, z, w] = numbers(color)[..] else { panic!("{color}") };
            settings
                .Viewport_Collision_Hit_Filter_Colors
                .insert(key.clone(), sb_settings::settings::Vector4 { x, y, z, w });
        }
        for theirs in case["Colors"].as_array().unwrap() {
            let ours = hit_filter(&settings, game, whole(&theirs["Filter"]));
            let theirs = theirs["Color"].as_array().map(|_| numbers(&theirs["Color"]));
            assert_eq!(ours.map(Vec::from), theirs, "{game}");
        }
        assert_eq!(transparent(&settings, game), is(&case["Transparent"]));
        see_through += usize::from(transparent(&settings, game));
    }
    assert!((8..20).contains(&see_through), "{see_through}");
}
