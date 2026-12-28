//! Check the models and placements seen by the viewport without opening a graphics device.
use base64::prelude::{Engine, BASE64_STANDARD};
use ed_param::bank::{MapParam, ParamBanks};
use ed_param::edit_core::{FieldEdit, ParamField, SetFields};
use sb_contract::HistoryId;
use sb_edit::Edit;
use sb_settings::RenderFilter;
use sb_viewport::ObjectKind;

use super::*;
use crate::scene::snapshot::Snapshot;

const MAP: &str = "m10_02_00_00";
const HISTORY: HistoryId = HistoryId { editor: "param", view: 0 };

/// The files and expected generator models from the C# MapGenerators fixtures.
fn generators(case: &str) -> (World, Vec<String>) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/generators/{case}.json"));
    let case: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let mut files = Vec::new();
    for (file, bytes) in case["Files"].as_object().unwrap() {
        let path = file.strip_prefix("game/").unwrap().to_owned();
        files.push((path, BASE64_STANDARD.decode(bytes.as_str().unwrap()).unwrap()));
    }
    let msb = MapFile::new(ProjectType::DS2S).unwrap().to_bytes().unwrap();
    let project = [(format!("map/{MAP}/{MAP}.msb"), msb)];
    let world = World::with_game_files(ProjectType::DS2S, &files, &project, &[], |_| {});
    let cx = TaskContext::detached(&world.host, Some(world.id));
    world.host.shared.editor("param").unwrap().clone().load(&cx).unwrap();
    load(&world, MAP);
    let expected = case["Objects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|line| line.as_str()?.strip_prefix("DS2Generator|"))
        .map(|line| line.rsplit('|').next().unwrap().to_owned())
        .collect();
    (world, expected)
}

fn snapshot(world: &World) -> Snapshot {
    read(world, |project| Snapshot::of(project, 0).unwrap())
}

#[test]
fn ds2_generator_models_match_csharp_including_duplicates_and_missing_links() {
    for case in ["plain", "duplicates"] {
        let (world, expected) = generators(case);
        let scene = snapshot(&world);
        let enemies = scene.maps[0].items.values().filter(|object| object.kind == ObjectKind::Enemy);
        let models: Vec<_> = enemies
            .map(|object| {
                assert!(object.filter == RenderFilter::Character);
                object.model.clone().unwrap_or_default()
            })
            .collect();
        assert_eq!(models, expected, "{case}");
    }
}

#[test]
fn ds2_generator_models_and_locations_refresh_on_param_edits_and_undo() {
    let (world, _) = generators("plain");
    let original = snapshot(&world);
    assert!(Arc::ptr_eq(&original.maps[0], &snapshot(&world).maps[0]));
    let first = original.maps[0].items.values().find(|item| item.model.as_deref() == Some("c0120")).unwrap();
    let current = || snapshot(&world).maps[0].items[&first.id].clone();

    // Exercise Param Editor history directly, without invalidating the MSB.
    let change = |param: MapParam, id, field: &str, value: &str| {
        let row = world.uid(&param.name(MAP), id);
        edit(&world, |project| {
            let doc = project.parts.get::<ParamBanks>()?.primary.map_param(param, MAP).unwrap();
            assert!(original.docs.contains(&doc.id));
            let column = *doc.param().column(field).unwrap();
            let change =
                FieldEdit { row, field: ParamField::Column(column), value: column.parse_value(value).unwrap() };
            let action = SetFields::new(project, vec![change])?.unwrap();
            project.execute(HISTORY, Box::new(action))
        });
    };
    change(MapParam::Generator, 10, "GeneratorRegistParam", "2");
    assert_eq!(current().model.as_deref(), Some("c5010"));
    change(MapParam::GeneratorRegist, 2, "EnemyId", "999");
    assert!(current().model.is_none());
    change(MapParam::GeneratorLocation, 10, "PositionX", "1234");
    assert_eq!(current().place.position.x, 1234.0);
    let undo = || assert!(edit(&world, |project| project.undo(HISTORY)).is_some());
    undo();
    assert_eq!(current().place.position, first.place.position);
    undo();
    assert_eq!(current().model.as_deref(), Some("c5010"));
    undo();
    assert_eq!(current().model, first.model);
}
