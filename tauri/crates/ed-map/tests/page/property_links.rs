//! A real ER map, text bank and asset metadata. Two projects share one
//! editor registry to catch any cross-project reuse of resolved text.
use super::*;
use ed_param::bank::{Bank, ParamBanks};
use ed_text::text_core::TextEditor;
use sb_assets::{Btab, BtabEntry};
use sb_containers::{
    binder::{Bxf4, FileFlags},
    BinderFile, Bnd4,
};
use sb_core::reference_helpers::{Link, Resolved, Resolver};
use sb_io::SoulsFile;
use sb_params::{Param, ParamDef};
use sb_scripts::fmg::{Entry, Fmg, FmgVersion};

const ASSET: &str = "AEG099_600";
const MASK: &str = "UnkModelMaskAndAnimID";

struct Effects;
impl Resolver for Effects {
    fn resolve(&self, _: &Project, link: &Link, id: i64) -> Option<Resolved> {
        matches!(link, Link::Effect).then(|| if id == 456 { Resolved::Found(vec![]) } else { Resolved::Unread })
    }
}

fn sfx() -> ParamBanks {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Smithbox.Data/Assets/PARAM/ER/Defs");
    let def = ParamDef::from_xml(&fs::read(folder.join("AssetModelSfxParam.xml")).unwrap(), true).unwrap();
    let mut table = Param::from_paramdef(Arc::new(def), false, u64::MAX).unwrap();
    table.add_row(table.new_row(99_600_000, None)).unwrap();
    for (field, data) in [("sfxId_0", "123"), ("sfxId_1", "456"), ("dmypolyId_0", "5")] {
        let column = *table.column(field).unwrap();
        table.set_value(0, &column, &column.parse_value(data).unwrap()).unwrap();
    }
    let mut banks = ParamBanks::default();
    banks.primary = Bank::of_params([("AssetModelSfxParam".into(), table)]);
    banks
}

fn add_project(host: Arc<Host>, message: &str) -> World {
    let folder = std::env::temp_dir().join(format!("ed-map-property-links-{}-{message}", std::process::id()));
    fs::create_dir_all(folder.join("project/map/mapstudio")).unwrap();
    fs::create_dir_all(folder.join("game/msg/engus")).unwrap();
    let mut text = Fmg::new(FmgVersion::DarkSouls3);
    text.entries.push(Entry { id: 23, text: Some(message.to_owned()) });
    let fmg = BinderFile::new(FileFlags::FLAG1, 2, Some("2.fmg".into()), text.to_bytes().unwrap());
    let menu = Bnd4 { files: vec![fmg], ..Bnd4::default() };
    fs::write(folder.join("game/msg/engus/menu_dlc02.msgbnd.dcx"), menu.to_bytes().unwrap()).unwrap();

    let mut map = MapFile::new(ProjectType::ER).unwrap();
    for n in 0..2 {
        add(map.parts_mut(), "Asset", &format!("asset{n}"), &[("ModelName", ASSET)]);
    }
    add(map.regions_mut(), "Message", "sign", &[("ActivationPartName", "asset0")]);
    add(map.regions_mut(), "Connection", "exit", &[]);
    map.rebuild_models(DUNGEON);
    fs::write(folder.join(format!("project/map/mapstudio/{DUNGEON}.msb.dcx")), map.to_bytes().unwrap()).unwrap();

    let descriptor = Descriptor {
        project_guid: message.to_owned(),
        project_type: ProjectType::ER,
        project_path: folder.join("project").display().to_string(),
        data_path: folder.join("game").display().to_string(),
        enable_map_editor: true,
        enable_text_editor: true,
        enable_param_editor: true,
        enable_fx_editor: true,
        enable_model_editor: true,
        ..Descriptor::default()
    };
    let model =
        ProjectModel::open(&descriptor, &host.shared.get::<Settings>(), &sb_project::vfs::english(), |_| Ok(()))
            .unwrap()
            .0;
    let id = host
        .add_project(|project| {
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            project.parts.insert(sfx());
            Ok(())
        })
        .unwrap();
    let cx = TaskContext::detached(&host, Some(id));
    TextEditor.load(&cx).unwrap();
    host.shared.editor("map").unwrap().clone().load(&cx).unwrap();
    let w = World { maps: vec![DUNGEON.to_owned()], host, id, folder };
    w.open(&[DUNGEON]);
    let sign = w.object(DUNGEON, "sign");
    w.call("props/edit", property_args(&[sign], "MessageID", &["23"]));
    w
}

fn host() -> Arc<Host> {
    let shared = Shared::default();
    let folder = std::env::temp_dir().join(format!("ed-map-props-{}", std::process::id()));
    sb_settings::load_from(&shared, &folder);
    let mut registry = Registry::default();
    sb_edit::register(&mut registry);
    registry.module("sb-core/props", sb_core::props::register);
    sb_contract::register(&mut registry);
    ed_text::register(&mut registry);
    ed_map::register(&mut registry);
    registry.service::<dyn Resolver>(Arc::new(Effects));
    Host::new(shared, registry)
}

fn decorations(w: &World, ids: &[u32], path: &str) -> Vec<Value> {
    let answer = w.call("props/rows", json!({"target":target(ids),"open":[]}));
    let row = answer["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["path"] == path)
        .unwrap_or_else(|| panic!("missing {path}"));
    row["decorations"].as_array().unwrap().clone()
}

/// Two bakes name the same material, with only the first having a complete texture pair.
fn atlas_world() -> World {
    let world = World::new(ProjectType::BB, &[DUNGEON], "Region");
    let dir = world.folder.join("project/map");
    fs::create_dir_all(dir.join(DUNGEON)).unwrap();
    fs::create_dir_all(dir.join("m10")).unwrap();
    let entry = BtabEntry {
        part_name: "o000100_9000".into(),
        material_name: "stone".into(),
        atlas_id: 3,
        ..Default::default()
    };
    let atlas = Btab { long_format: true, entries: vec![entry], ..Default::default() }.to_bytes().unwrap();
    for bake in ["0000", "0001"] {
        fs::write(dir.join(format!("{DUNGEON}/{DUNGEON}_{bake}.btab.dcx")), &atlas).unwrap();
    }
    let files = (0..2)
        .map(|id| {
            let name = format!("\\10000000_o000100_gi_0000_00_dol_{id:02}_atlas003.tpf.dcx");
            BinderFile::new(FileFlags::FLAG1, id, Some(name), vec![0])
        })
        .collect();
    let (header, data) = Bxf4 { files, ..Default::default() }.write().unwrap();
    fs::write(dir.join("m10/gi_env_m10.tpfbhd"), header).unwrap();
    fs::write(dir.join("m10/gi_env_m10.tpfbdt"), data).unwrap();
    let world = world.opened(ProjectType::BB);
    let meta = sb_maps::meta::MapMeta::load(ProjectType::BB, &sb_project::vfs::english()).0;
    world.edit(|p| {
        p.parts.get_mut::<MapData>()?.meta = Arc::new(meta);
        Ok(())
    });
    world.open(&[DUNGEON]);
    world
}

#[test]
fn light_atlas_links_distinguish_bakes_and_watch_each_btab() {
    let world = atlas_world();
    let part = world.object(DUNGEON, "o000100_9000");
    world.call("map/select", json!({"view": 0, "mode": "Replace", "objects": [part]}));
    let info = world.call("map/properties/info", json!({"view":0}));
    assert_eq!(info["canAddAtlas"], true);
    let links = decorations(&world, &[part], "ModelName");
    let labels: Vec<_> = links.iter().filter_map(|d| d["data"]["label"].as_str()).collect();
    for bake in ["0000", "0001"] {
        let suffix = format!("{DUNGEON}_{bake} · stone");
        assert!(labels.iter().any(|label| label.ends_with(&suffix)), "{links:?}");
    }
    let docs = world.read(|p| {
        let map = p.parts.get::<MapSession>().unwrap().find(DUNGEON).unwrap();
        map.files().iter().filter(|f| f.kind == FileKind::BTAB).map(|f| json!(f.doc)).collect::<Vec<_>>()
    });
    assert_eq!(docs.len(), 2);
    assert!(docs.iter().all(|doc| info["docs"].as_array().unwrap().contains(doc)));
}

#[test]
fn light_atlas_picker_checks_the_reviewed_file_model_texture_and_uvs() {
    let world = atlas_world();
    let part = world.object(DUNGEON, "o000100_9001");
    let files = world.call("map/light-atlas/files", json!({"part":part}));
    let file = files.as_array().unwrap().iter().find(|f| f["bake"] == "0000").unwrap();
    let node = &file["node"];
    let target = json!({"part":part, "file":node});
    let catalog = world.call("map/light-atlas/textures", target.clone());
    assert_eq!(catalog, json!({"model":"o000100","ids":[3]}));
    let regions = world.call("map/light-atlas/regions", with(target, json!({"atlasId":3})));
    let region = &regions[0];
    let choice = json!({"part":part, "file":file, "model":"o000100", "atlasId":3, "region":region});
    let apply = |args| world.try_call("map/light-atlas/apply", args);
    for stale in [
        json!({"model":"o000200"}),
        json!({"file":with(file.clone(),json!({"bake":"0001"}))}),
        json!({"file":with(file.clone(),json!({"hasEntry":true}))}),
        json!({"atlasId":4, "region":null}),
        json!({"region":with(region.clone(),json!({"offset":[0.25,0]}))}),
        json!({"region":with(region.clone(),json!({"scale":[0.5,1]}))}),
    ] {
        assert_eq!(apply(with(choice.clone(), stale)).unwrap_err().code, ErrorCode::Conflict);
    }
    world.call("map/contents/fold", of_contents(json!({"row":node,"open":false})));
    let changes = apply(choice.clone()).unwrap();
    let added = &changes["reveal"]["objects"][0];
    assert!(added.is_number());
    assert_eq!(apply(choice).unwrap_err().code, ErrorCode::Conflict);
    assert!(!world.contents(json!({})).rows.iter().any(|row| row["id"] == *added));
    world.call("map/contents/reveal", of_contents(json!({"object":added})));
    assert!(world.contents(json!({})).rows.iter().any(|row| row["id"] == *added));
}

#[test]
fn property_links_stay_in_their_project() {
    let host = host();
    let a = add_project(host.clone(), "Moss");
    let b = add_project(host, "Stone");
    for (w, message) in [(&a, "Moss"), (&b, "Stone"), (&a, "Moss")] {
        let sign = w.object(DUNGEON, "sign");
        let entry = decorations(w, &[sign], "MessageID");
        assert!(
            entry.iter().any(|d| d["text"] == message && d["command"] == "text/select/English/menu_dlc02/2.fmg/23"),
            "{entry:?}"
        );
    }
    let asset = a.object(DUNGEON, "asset0");
    let links = decorations(&a, &[asset], "ModelName");
    assert!(links.iter().any(|d| d["command"] == "model/load/AEG099_600/Asset"), "{links:?}");
    let slots = decorations(&a, &[asset], "AssetSfxParamRelativeID");
    for expected in ["param/select/-1/AssetModelSfxParam/99600000", "fx/select/123"] {
        assert!(slots.iter().any(|d| d["command"] == expected), "{slots:?}");
    }
    assert!(slots.iter().any(|d| d["kind"] == "Warning"));
    assert!(!slots.iter().any(|d| d["command"] == "fx/select/456"));

    let sign = a.object(DUNGEON, "sign");
    let tied = decorations(&a, &[sign], "ActivationPartName");
    assert!(tied.iter().any(|d| d["data"]["info"]["id"] == asset), "{tied:?}");
    a.call("props/edit", property_args(&[sign], "ActivationPartName", &["missing"]));
    let missing = decorations(&a, &[sign], "ActivationPartName");
    assert!(!missing.iter().any(|d| d["name"] == "map/object-link"));
    assert!(missing.iter().any(|d| d["kind"] == "Warning"));

    let region = a.object(DUNGEON, "exit");
    a.call("props/edit", property_args(&[region], "TargetMapID[0]", &["60"]));
    a.call("map/select", json!({"view":0,"objects":[region],"mode":"Replace"}));
    let exit = a.call("map/properties/related", json!({"view":0,"object":region}));
    assert_eq!(exit["destination"]["name"], "m60_00_00_00");
}

#[test]
fn region_destinations_load_only_the_reviewed_target() {
    const TARGET: &str = "m11_00_00_00";
    let w = World::new(ProjectType::ER, &[DUNGEON, TARGET], "Connection");
    w.open(&[DUNGEON]);
    let region = w.object(DUNGEON, "first");
    w.call("map/select", json!({"view":0,"objects":[region],"mode":"Replace"}));
    let details = || w.call("map/properties/related", json!({"view":0,"object":region}));
    let load =
        |info: &Value| w.try_call("map/properties/connection", json!({"stamp":info["stamp"],"change":{"kind":"Load"}}));

    w.call("props/edit", property_args(&[region], "TargetMapID[0]", &["99"]));
    w.call("props/edit", property_args(&[region], "TargetMapID[3]", &["-1"]));
    let missing = details();
    assert_eq!(missing["destination"]["name"], "m99_00_00_00");
    assert_eq!(missing["destination"]["exists"], false);
    assert!(load(&missing).is_err());

    w.call("props/edit", property_args(&[region], "TargetMapID[0]", &["11"]));
    assert!(load(&missing).is_err(), "the previous stamp must not load a newly assigned destination");
    let closed = details();
    assert_eq!(closed["destination"]["name"], TARGET);
    assert_eq!(closed["destination"]["exists"], true);
    assert!(closed["destination"]["loaded"].is_null());
    load(&closed).unwrap();
    w.finish_loads();
    let open = details();
    assert_eq!(open["destination"]["loaded"], 0);
    assert_eq!(open["stamp"]["target"][0], json!(w.doc(TARGET)));
    assert!(load(&closed).is_err(), "the destination opened meanwhile");
}

#[test]
fn property_asset_mask_edits_are_atomic_and_preserve_the_other_pairs() {
    let w = add_project(host(), "Pose");
    let objects = ["asset0", "asset1"].map(|name| w.object(DUNGEON, name));
    let read = || {
        objects.map(|id| {
            w.read(|p| {
                p.parts.get::<MapSession>().unwrap().map_of(id).unwrap().value(id, MASK).unwrap().as_integer().unwrap()
            })
        })
    };
    for (object, value) in objects.into_iter().zip(["101001", "202002"]) {
        w.call("props/edit", property_args(&[object], MASK, &[value]));
    }
    let request = |section, mask| {
        let data = decorations(&w, &objects, MASK).into_iter().find(|d| d["name"] == "map/mask").unwrap();
        json!({"values":data["data"]["values"],"section":section,"mask":mask})
    };
    let change = |args| w.try_call("map/properties/asset-mask", args);
    let one = request(1, Some(30));
    assert!(change(request(4, None)).is_err());
    assert!(change(request(0, Some(90))).is_err());
    assert_eq!(read(), [101001, 202002]);
    change(one.clone()).unwrap();
    assert_eq!(read(), [103001, 203002]);
    assert!(change(one).is_err());
    change(request(2, None)).unwrap();
    assert_eq!(read(), [-1, -1]);
    let undo = || w.call("edit/undo", json!({"editor":"map","view":0}));
    undo();
    assert_eq!(read(), [103001, 203002]);
    undo();
    assert_eq!(read(), [101001, 202002]);
}
