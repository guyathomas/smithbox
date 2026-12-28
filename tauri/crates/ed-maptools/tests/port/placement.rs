use super::{
    make, request,
    support::{World, MAP},
};
use ed_maptools::port::{
    config::HitFilter,
    msb::{
        bounds::Bounds,
        place::{PartNames, Target},
        shell,
        source::Part,
    },
};
use sb_assets::flver::flver2::Flver2;
use sb_containers::{binder::FileFlags, read_file, BinderFile, Bnd4};
use sb_contract::{Descriptor, ProjectType};
use sb_core::app_host::Projects;
use sb_io::{SoulsFile, Vector3};
use sb_msb::{er, nr, Param, Shape};
use sb_settings::{ParamSaveCompressionType, Settings};
use serde_json::{json, Value};
use std::{fs, path::Path, sync::Arc};

#[test]
fn placements_start_at_a_free_suffix_and_clear_nr_scenarios_and_er_group_data() {
    let source = Part {
        name: "source".into(),
        model: "old".into(),
        position: Vector3::new(1., 2., 3.),
        rotation: Vector3::splat(30.),
        scale: Vector3::ONE,
        hit: 249,
    };
    let mut parts = Param::<er::parts::Part>::default();
    parts.entries.push(make("MapPiece", "aeg123_001_0000"));
    let mut names = PartNames::new(&parts);
    let mut filter = HitFilter::default();
    let mut donor: er::parts::Part = make("Collision", "donor");
    donor.entity_id = 749;
    donor.entity_group_ids.fill(3);
    if let er::parts::PartData::Collision(p) = &mut donor.data {
        p.display_data_struct.display_groups.fill(12);
        p.display_group_struct.disp_groups.fill(31);
        p.hit_filter_id = 13;
    }
    let placed = donor.place(&source, Vector3::splat(-1.), "h123456", &mut names, &mut filter).unwrap();
    assert_eq!(placed.position, Vector3::new(0., 1., 2.));
    assert_eq!(placed.rotation, source.rotation);
    assert_eq!(placed.entity_group_ids, [0; 8]);
    assert_eq!(placed.entity_id, 0);
    let er::parts::PartData::Collision(p) = placed.data else { panic!() };
    assert_eq!(p.hit_filter_id, 8);
    assert_eq!(p.display_group_struct.disp_groups, [0; 8]);
    assert_eq!(p.display_data_struct.display_groups, [0; 8]);

    let mut donor: nr::parts::Part = make("Asset", "donor");
    donor.model_name = Some("AEG100_500".into());
    donor.sib_path = r"N:\asset\AEG100_500.sib".into();
    if let nr::parts::PartData::Asset(p) = &mut donor.data {
        p.entity_data.entity_id = 450;
        p.entity_data.variation = 8;
        p.entity_data.random_appear_param_id = 100;
        p.unk_a8_data.scenario_placement_key0 = 2;
        p.unk_a8_data.scenario_placement_key1 = 3;
        p.unk_a8_data.scenario_placement_step = 4;
    }
    for instance in [1, 2] {
        let placed = donor.place(&source, Vector3::ZERO, "AEG123_001", &mut names, &mut filter).unwrap();
        assert_eq!(placed.name, format!("AEG123_001_{instance:04}"));
        assert_eq!(placed.instance_id, instance);
        assert_eq!(placed.sib_path, r"N:\asset\AEG123_001.sib");
        let nr::parts::PartData::Asset(p) = placed.data else { panic!() };
        assert_eq!(
            (p.entity_data.entity_id, p.entity_data.variation, p.entity_data.random_appear_param_id),
            (0, -1, 0)
        );
        assert_eq!(
            (
                p.unk_a8_data.scenario_placement_key0,
                p.unk_a8_data.scenario_placement_key1,
                p.unk_a8_data.scenario_placement_step
            ),
            (-1, -1, -1)
        );
    }
}

#[test]
fn fitted_shell_is_a_double_sided_box_centered_on_the_target() {
    let mut model = Flver2::from_bytes(include_bytes!("../fixtures/port/er.flver")).unwrap();
    let volume = Bounds { min: Vector3::new(-50., 5., 11.), max: Vector3::new(60., 25., 111.) };
    shell::fit(&mut model, volume, "m10_00_00_00_900321", "m900321").unwrap();
    let back = Flver2::from_bytes(&model.to_bytes().unwrap()).unwrap();
    assert_eq!(back.meshes.len(), 1);
    let mesh = &back.meshes[0];
    assert_eq!(mesh.vertices.len(), 24);
    assert_eq!(mesh.face_sets[0].indices.len(), 36);
    assert!(!mesh.face_sets[0].cull_backfaces);
    let bb = mesh.bounding_box.as_ref().unwrap();
    assert_eq!(bb.min, Vector3::new(55., 10., 50.));
    assert_eq!(bb.unk, Vector3::new(5., 15., 61.));
}

fn put(path: impl AsRef<Path>, bytes: &[u8]) {
    let path = path.as_ref();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn binder(map: &str, data: &[u8]) -> Vec<u8> {
    let mut bnd = Bnd4 { version: "07D7R6".into(), ..Default::default() };
    bnd.files.push(BinderFile::new(
        FileFlags::FLAG1,
        0,
        Some(format!(r"N:\map\{map}\{map}_000007.flver")),
        data.to_vec(),
    ));
    bnd.to_bytes().unwrap()
}

const SOURCE: &str = "m11_00_00_00";
const MAP_FILE: &str = "map/mapstudio/m10_00_00_00.msb.dcx";
const OUT: &str = "map/m10/m10_00_00_00/m10_00_00_00_900000.mapbnd.dcx";

fn world() -> World {
    world_with(|_, _, _, _| {})
}

pub(super) fn world_with(setup: impl FnOnce(&Path, &Path, &mut nr::MapFile, &mut er::MapFile)) -> World {
    let w = World::with_project(ProjectType::ER, |p| {
        let game = p.parent().unwrap().join("game");
        let source = p.parent().unwrap().join("from");
        fs::create_dir_all(source.join("project")).unwrap();
        let mut nr = nr::MapFile::default();
        nr.models.entries.push(make("MapPiece", "m000007"));
        for i in 0..2 {
            let mut part: nr::parts::Part = make("MapPiece", &format!("m000007_{i:04}"));
            part.position = Vector3::new(i as f32, 20., 30.);
            part.model_name = Some("m000007".into());
            nr.parts.entries.push(part);
        }
        put(
            source.join(format!("game/map/m11/{SOURCE}/{SOURCE}_000007.mapbnd.dcx")),
            &binder(SOURCE, include_bytes!("../fixtures/port/nr.flver")),
        );
        let mut er = er::MapFile::default();
        er.models.entries.push(make("MapPiece", "m000007"));
        let mut donor: er::parts::Part = make("MapPiece", "vanilla");
        donor.model_name = Some("m000007".into());
        er.parts.entries.push(donor.clone());
        let mut region: er::regions::Region = make("EnvironmentMapEffectBox", "Env_Box045");
        region.shape = Shape::Box { width: 10., height: 20., depth: 30. };
        er.regions.entries.push(region);
        setup(&source.join("game"), &game, &mut nr, &mut er);
        put(source.join(format!("game/map/mapstudio/{SOURCE}.msb.dcx")), &nr.to_bytes().unwrap());
        put(game.join(MAP_FILE), &er.to_bytes().unwrap());
        donor.name = "own".to_owned();
        donor.position.x = 7.;
        er.parts.entries.push(donor);
        put(p.join(MAP_FILE), &er.to_bytes().unwrap());
        put(
            game.join(format!("map/m10/{MAP}/{MAP}_000007.mapbnd.dcx")),
            &binder(MAP, include_bytes!("../fixtures/port/er.flver")),
        );
    });
    w.host.shared.update::<Settings, _>(|s| {
        s.param_editor.ParamEditor_CompressionOverride = ParamSaveCompressionType::DCX_DFLT_10000_44_9
    });
    let descriptor = Descriptor {
        project_name: "Source".into(),
        project_guid: "source".into(),
        project_type: ProjectType::NR,
        data_path: w.folder.join("from/game").display().to_string(),
        project_path: w.folder.join("from/project").display().to_string(),
        enable_map_editor: true,
        ..Default::default()
    };
    w.host.shared.update::<Projects, _>(|p| p.list.push(Arc::new(descriptor)));
    w
}

fn read(w: &World) -> er::MapFile {
    read_file::<er::MapFile>(&fs::read(w.folder.join("project").join(MAP_FILE)).unwrap()).unwrap().0
}

#[test]
fn a_file_added_after_the_scan_cannot_be_claimed_by_a_new_port_allocation() {
    use ed_maptools::port::{game::Game, manifest::Manifest, stage::Stage};
    use sb_contract::TaskContext;
    use sb_project::project_model::ProjectModel;

    let w = world();
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let model = cx.read(|p| Ok(p.parts.get::<ProjectModel>()?.clone())).unwrap();
    let game = Game::from_model(&cx, &model).unwrap();
    let mut manifest = Manifest::default();
    let mut new = Stage::for_manifest(&manifest);
    manifest.models.insert("nrer-asset|aeg001_123".into(), "AEG903_307".into());
    manifest.aet_ids.insert("nrer|aet001_123".into(), 904_101);
    let mut repeated = Stage::for_manifest(&manifest);
    for path in [
        "/asset/aeg/aeg903/aeg903_307.geombnd.dcx",
        "/asset/aeg/aeg903/aeg903_307_h.geomhkxbnd.dcx",
        "/asset/aet/aet904/aet904_101.tpf.dcx",
        "/asset/aet/aet904/aet904_101_l.tpf.dcx",
    ] {
        let file = w.folder.join("project").join(&path[1..]);
        put(&file, b"user");
        assert!(new.put(&game, path, vec![]).is_err(), "{path}");
        repeated.put(&game, path, vec![]).unwrap();
        assert_eq!(fs::read(file).unwrap(), b"user");
    }
}

#[test]
fn the_target_msb_reserves_models_even_without_a_binder() {
    let w = world();
    let project = w.folder.join("project");
    let mut map = read(&w);
    map.models.entries.push(make("MapPiece", "m900000"));
    let mut part: er::parts::Part = make("MapPiece", "in-progress");
    part.model_name = Some("m900000".into());
    part.position.y = 13.;
    map.parts.entries.push(part);
    put(project.join(MAP_FILE), &map.to_bytes().unwrap());
    let mut args = request();
    args.clear_target = false;
    w.call("map/port/run", json!(args));
    let saved = read(&w);
    assert_eq!(saved.parts.find("in-progress").unwrap().position.y, 13.);
    assert!(saved.parts.find("m900001_0000").is_some());
    assert!(!project.join(OUT).exists());

    // Editing a different part and saving with a different entry order
    // must not prevent an ordinary re-port with a new translation.
    let mut edited = saved;
    edited.parts.entries.iter_mut().find(|part| part.name == "in-progress").unwrap().position.y = 37.;
    edited.parts.entries.reverse();
    put(project.join(MAP_FILE), &edited.to_bytes().unwrap());
    args.offset[1] = 4.;
    w.call("map/port/run", json!(args));
    let saved = read(&w);
    assert_eq!(saved.parts.find("in-progress").unwrap().position.y, 37.);
    assert_eq!(saved.parts.find("m900001_0000").unwrap().position.y, 24.);
}

#[test]
fn a_repeated_port_cannot_erase_user_placements_changes_or_references() {
    let w = world();
    let project = w.folder.join("project");
    let manifest = project.join(".smithbox/port/NR_ER.json");
    let args = json!(request());
    w.call("map/port/run", args.clone());
    let path = project.join(MAP_FILE);
    let map = read(&w);
    let placed = "m900000_0000";
    let mut moved = map.clone();
    moved.parts.entries.iter_mut().find(|part| part.name == placed).unwrap().position.z += 7.;
    let mut extra = map.clone();
    let mut user = map.parts.find(placed).unwrap().clone();
    user.name = "m900000_0002".into();
    user.instance_id = 2;
    extra.parts.entries.push(user);
    let mut linked = map.clone();
    let mut event: er::events::Event = make("Treasure", "reward");
    event.part_name = Some(placed.to_owned());
    linked.events.entries.push(event);
    let mut region = map;
    region.regions.entries.iter_mut().find(|r| r.name != "Env_Box045").unwrap().position.x += 1.;
    let original_manifest = fs::read(&manifest).unwrap();
    let original_model = fs::read(project.join(OUT)).unwrap();
    for changed in [moved, extra, linked, region] {
        let bytes = changed.to_bytes().unwrap();
        put(&path, &bytes);
        let error = w.try_call("map/port/run", args.clone()).unwrap_err();
        assert_eq!(error.code, sb_contract::ErrorCode::Conflict, "{error}");
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(fs::read(&manifest).unwrap(), original_manifest);
        assert_eq!(fs::read(project.join(OUT)).unwrap(), original_model);
    }
}

#[test]
fn csharp_manifests_keep_their_allocations_and_require_a_matching_first_repeat() {
    use ed_maptools::port::manifest::Manifest;
    for fixture in [
        include_bytes!("../fixtures/port/ds3-manifest.json").as_slice(),
        include_bytes!("../fixtures/port/nr-manifest.json").as_slice(),
        include_bytes!("../fixtures/port/sdt-manifest.json").as_slice(),
    ] {
        let original: Value = serde_json::from_slice(fixture).unwrap();
        assert_eq!(serde_json::to_value(Manifest::read(fixture).unwrap()).unwrap(), original);
    }
    let w = world();
    let project = w.folder.join("project");
    let manifest = project.join(".smithbox/port/NR_ER.json");
    let mut args = request();
    w.call("map/port/run", json!(args));
    let mut legacy: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    assert!(legacy.as_object_mut().unwrap().remove("PlacementDigests").is_some());
    assert!(legacy.as_object_mut().unwrap().remove("FileDigests").is_some());
    let bytes = serde_json::to_vec(&legacy).unwrap();
    put(&manifest, &bytes);
    let before = fs::read(project.join(MAP_FILE)).unwrap();
    args.offset[0] = 3.;
    let error = w.try_call("map/port/run", json!(args)).unwrap_err();
    assert_eq!(error.code, sb_contract::ErrorCode::Conflict, "{error}");
    assert_eq!(fs::read(&manifest).unwrap(), bytes);
    assert_eq!(fs::read(project.join(MAP_FILE)).unwrap(), before);
    args.offset[0] = 0.;
    w.call("map/port/run", json!(args));
    let adopted = Manifest::read(&fs::read(&manifest).unwrap()).unwrap();
    assert!(adopted.placement_digests.contains_key(MAP));
    assert!(adopted.file_digests.contains_key(&format!("/{OUT}")));
    assert_eq!(serde_json::to_value(&adopted.models).unwrap(), legacy["Models"]);
}

#[test]
fn a_second_port_preserves_a_model_edited_outside_the_map_editor() {
    let w = world();
    let project = w.folder.join("project");
    let manifest = project.join(".smithbox/port/NR_ER.json");
    let args = request();
    w.call("map/port/run", json!(args));
    let model = project.join(OUT);
    let before = fs::read(project.join(MAP_FILE)).unwrap();
    let saved = fs::read(&manifest).unwrap();
    let original = fs::read(&model).unwrap();
    let mut edited = original.clone();
    let end = edited.len() - 1;
    edited[end] ^= 1;
    put(&model, &edited);
    let task: sb_contract::TaskId = serde_json::from_str(
        &w.host
            .call(sb_contract::Call { name: "map/port/run".into(), project: Some(w.id), args: json!(args) })
            .unwrap()
            .into_json()
            .unwrap(),
    )
    .unwrap();
    let failure = w.host.shared.tasks().wait(task).err().unwrap();
    assert_eq!(failure.code, sb_contract::ErrorCode::Conflict, "{failure}");
    assert!(failure.message.contains(OUT));
    let log = w.call("map/port/log", json!({"task": task}));
    let report = Path::new(log["reportPath"].as_str().unwrap());
    assert_eq!(report.parent().unwrap(), manifest.parent().unwrap());
    assert!(failure.details.unwrap().contains(&report.display().to_string()));
    let text = fs::read_to_string(report).unwrap();
    assert!(text.contains("Reading project files"));
    assert!(text.contains(&failure.message));
    assert!(text.contains("1 failed check,"));
    assert!(log["lines"]
        .as_array()
        .unwrap()
        .iter()
        .any(|line| line["text"] == "Saving the port to the target project"));
    let unknown = w.call("map/port/log", json!({"task": 0}));
    assert!(unknown["lines"].as_array().unwrap().is_empty());
    assert!(unknown["reportPath"].is_null());
    assert_eq!(fs::read(&model).unwrap(), edited);
    assert_eq!(fs::read(&manifest).unwrap(), saved);
    assert_eq!(fs::read(project.join(MAP_FILE)).unwrap(), before);
    put(&model, &original);
    w.call("map/port/run", json!(args));
    assert_eq!(fs::read(&model).unwrap(), original);
}

#[test]
fn an_unwritable_report_cannot_hide_the_original_failure() {
    let w = world();
    let occupied = w.folder.join("project/.smithbox/port");
    put(&occupied, b"not a directory");
    w.open(&[MAP]);
    let error = w.try_call("map/port/run", json!(request())).unwrap_err();
    assert_eq!(error.code, sb_contract::ErrorCode::Conflict);
    assert!(error.message.contains("Unload"));
    assert!(error.details.unwrap().contains("Could not save the port report"));
    assert_eq!(fs::read(occupied).unwrap(), b"not a directory");
}

#[test]
fn two_project_port_round_trips_reuses_ids_restores_cleared_parts_and_refuses_loaded_targets() {
    let w = world();
    let projects = w.call("map/port/projects", Value::Null);
    assert_eq!(projects["projects"][0]["pair"], "NR_ER");
    let lists = w.call("map/port/maps", json!({"source":"source"}));
    assert!(lists["source"].as_array().unwrap().contains(&json!(SOURCE)));
    assert!(lists["target"].as_array().unwrap().contains(&json!(MAP)));
    let mut args = request();
    args.offset = [2., 4., 6.];
    let task: sb_contract::TaskId = serde_json::from_str(
        &w.host
            .call(sb_contract::Call { name: "map/port/run".into(), project: Some(w.id), args: json!(args) })
            .unwrap()
            .into_json()
            .unwrap(),
    )
    .unwrap();
    let report: Value = serde_json::from_str(&w.host.shared.tasks().wait(task).unwrap().into_json().unwrap()).unwrap();
    assert_eq!(report["files"], 2);
    assert_eq!(report["rows"], 0);
    assert!(Path::new(report["reportPath"].as_str().unwrap()).is_file());
    let log = w.call("map/port/log", json!({"task":task}));
    assert_eq!(log["reportPath"], report["reportPath"]);
    let text = fs::read_to_string(report["reportPath"].as_str().unwrap()).unwrap();
    assert!(text.contains("m11_00_00_00 -> m10_00_00_00, offset [2.0, 4.0, 6.0]"));
    assert!(log["lines"]
        .as_array()
        .unwrap()
        .iter()
        .any(|line| line["text"].as_str().unwrap().contains("2 project files.")));
    let after = read(&w);
    assert_eq!(after.parts.entries.len(), 3);
    assert_eq!(after.parts.find("own").unwrap().position.x, 7.);
    assert_eq!(after.parts.find("m900000_0001").unwrap().position, Vector3::new(3., 24., 36.));
    assert_eq!(after.regions.entries.len(), 2);
    let bnd = w.folder.join("project").join(OUT);
    let bytes = fs::read(&bnd).unwrap();
    let rewritten = read_file::<Bnd4>(&bytes).unwrap().0;
    assert_eq!(Flver2::from_bytes(&rewritten.files[0].bytes).unwrap().header.version, 0x2001a);
    args.clear_target = false;
    let second = w.call("map/port/run", json!(args));
    assert_ne!(report["reportPath"], second["reportPath"]);
    let restored = read(&w);
    assert_eq!(restored.parts.entries.len(), 4);
    assert!(restored.parts.find("vanilla").is_some());
    assert_eq!(restored.regions.entries.len(), 2);
    assert_eq!(fs::read(&bnd).unwrap(), bytes);
    w.open(&[MAP]);
    assert!(w.try_call("map/port/run", json!(args)).is_err());
    assert_eq!(restored, read(&w));
}
