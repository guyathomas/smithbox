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

fn setting(color: &Value) -> sb_settings::Vector3 {
    let [x, y, z] = numbers(color)[..] else { panic!("{color}") };
    sb_settings::Vector3 { x, y, z }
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
            ..Default::default()
        };

        let file = read(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(file));
        let document =
            || HavokDocument::read(&file, HavokProfile::from_game(&game.to_string()).unwrap(), None).unwrap();
        let ours = match case["Kind"].as_str().unwrap() {
            "Collision" => {
                kinds[0] += 1;
                let entry = case["Entry"].as_str().unwrap().rsplit(['\\', '/']).next().unwrap();
                let container = case["Container"].as_str().unwrap();
                let color = colors::collision_color(&settings, entry, container, is(&case["Connect"]));
                collision_meshes(&document().objects, vector(color), "test")
            }
            "Navmesh" => {
                kinds[1] += 1;
                navmesh_meshes(&document().objects, navmesh_color(game, vector(navmesh))).unwrap()
            }
            _ => {
                kinds[2] += 1;
                let nvm = Nvm::read_from(&mut Reader::new(false, &file)).unwrap();
                vec![nvm_mesh(&nvm, [navmesh, gate].map(vector)).unwrap()]
            }
        };

        let mut theirs = case["Meshes"].as_array().unwrap().clone();
        if !case["Graph"].is_null() {
            theirs.push(case["Graph"].clone());
        }
        assert_eq!(ours.len(), theirs.len(), "{name}");
        for (ours, theirs) in ours.iter().zip(&theirs) {
            assert!(ours.vertices == bytes(&theirs["Vertices"]), "{name}: other vertices");
            let indices: Vec<u8> = ours.indices.iter().flat_map(|index| index.to_le_bytes()).collect();
            assert!(indices == bytes(&theirs["Indices"]), "{name}: other indices");
        }
        // Those of the C# are only around the cost graph, if there is one
        let around = if case["Graph"].is_null() { bounds_of(&ours) } else { ours.last().unwrap().bounds };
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
            settings.Viewport_Collision_Hit_Filter_Colors.insert(key.clone(), sb_settings::Vector4 { x, y, z, w });
        }
        for theirs in case["Colors"].as_array().unwrap() {
            let ours = hit_filter_color(&settings, game, whole(&theirs["Filter"]));
            let theirs = theirs["Color"].as_array().map(|_| numbers(&theirs["Color"]));
            assert_eq!(ours.map(Vec::from), theirs, "{game}");
        }
        assert_eq!(is_see_through(&settings, game), is(&case["Transparent"]));
        see_through += usize::from(is_see_through(&settings, game));
    }
    assert!((8..20).contains(&see_through), "{see_through}");
}
