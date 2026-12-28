use super::*;
use ed_map::companion::fog_textures;
use sb_assets::{Btab, BtabEntry};
use sb_containers::{BinderFile, Bnd4, Bxf4};
use sb_io::{SoulsFile, Vector3};
use sb_mapfiles::{
    acb::{Asset, AssetKind},
    aip::{AutoInvadePoint, BlockId},
    btpb::{BtpbVersion, Group},
    fvb::Volume,
    mpw::Panel,
    msld::{Area, Edge},
    Acb, Aip, Btpb, Fvb, Mpw, Msld,
};

fn file(id: i32, name: &str, data: Vec<u8>) -> BinderFile {
    BinderFile::new(Default::default(), id, Some(name.to_owned()), data)
}

#[test]
fn shared_aip_binder_preserves_edits_of_other_loaded_maps_and_unrelated_entries() {
    let maps = ["m60_40_40_00", "m60_41_40_00"];
    let mut binder = Bnd4::default();
    for (i, map) in maps.iter().enumerate() {
        let aip = Aip {
            version: 7,
            block_id: BlockId { area: 60, block: 40 + i as u8, region: 40, index: 0 },
            points: vec![AutoInvadePoint::default()],
        };
        binder.files.push(file(i as i32, &format!("folder/{map}.aip"), aip.to_bytes().unwrap()));
    }
    binder.files.push(file(2, "other.aip", vec![1, 2, 3]));
    let path = "other/autoinvadepoint.aipbnd";
    let world = World::new(ProjectType::ER, &maps, vec![(path.to_owned(), binder.to_bytes().unwrap())]);
    let read = || {
        let binder = Bnd4::from_bytes(&world.bytes(path)).unwrap();
        assert_eq!(binder.files[2].bytes, [1, 2, 3]);
        [0, 1].map(|i| {
            let aip = Aip::from_bytes(&binder.files[i].bytes).unwrap();
            assert_eq!(aip.version, 7);
            assert_eq!(aip.block_id.block, 40 + i as u8);
            aip.points[0].rotation_y
        })
    };
    for (i, map) in maps.iter().enumerate() {
        world.set(map, EntityKind::AutoInvadePoint, "RotationY", (i + 1) as f32);
    }
    world.save();
    assert_eq!(read(), [1., 2.]);
    world.undo();
    world.save();
    assert_eq!(read(), [1., 0.]);
}

#[test]
fn an_external_edit_to_the_same_aip_member_blocks_save_until_the_original_is_restored() {
    let map = "m60_40_40_00";
    let mut aip = Aip {
        version: 7,
        block_id: BlockId { area: 60, block: 40, region: 40, index: 0 },
        points: vec![AutoInvadePoint::default()],
    };
    let name = format!("folder/{map}.aip");
    let original = aip.to_bytes().unwrap();
    let mut binder = Bnd4::default();
    binder.files.push(file(0, &name, original.clone()));
    binder.files.push(file(1, "other.aip", vec![1]));
    let path = "other/autoinvadepoint.aipbnd";
    let world = World::new(ProjectType::ER, &[map], vec![(path.to_owned(), binder.to_bytes().unwrap())]);
    let target = world.folder.join("project").join(path);
    world.set(map, EntityKind::AutoInvadePoint, "RotationY", 1.0f32);
    binder.files[1].bytes = vec![2, 3];
    aip.points[0].rotation_y = 9.0;
    binder.files[0].bytes = aip.to_bytes().unwrap();
    let conflict = |binder: &Bnd4| {
        let bytes = binder.to_bytes().unwrap();
        fs::write(&target, &bytes).unwrap();
        let report = save_maps(&world.cx(), None).unwrap();
        assert_eq!(report.failed.len(), 1, "{report:?}");
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(world.bytes(path), bytes);
    };
    conflict(&binder);
    binder.files[0].bytes = original.clone();
    binder.files.push(file(2, &name.to_ascii_uppercase(), original));
    conflict(&binder);
    binder.files.pop();
    fs::write(&target, binder.to_bytes().unwrap()).unwrap();
    world.save();
    let written = Bnd4::from_bytes(&world.bytes(path)).unwrap();
    assert_eq!(Aip::from_bytes(&written.files[0].bytes).unwrap().points[0].rotation_y, 1.0);
    assert_eq!(written.files[1].bytes, [2, 3]);
}

#[test]
fn loose_multiplayer_walls_and_fog_volumes_use_edited_children_and_header() {
    let wall = Mpw { panels: vec![Panel::default()], ..Default::default() };
    let fog = Fvb {
        version: 2,
        volumes: vec![Volume {
            name: "mist".into(),
            guid: [9; 16],
            height_map_name: Some("base".into()),
            color_map_name: Some("BASE".into()),
            ..Default::default()
        }],
    };
    let map = "m60_40_40_00";
    let wall_path = format!("map/m60/{map}/{map}.mpw");
    let fog_path = format!("map/m60/{map}/{map}_0000.fvb");
    let world = World::new(
        ProjectType::ER,
        &[map],
        vec![(wall_path.clone(), wall.to_bytes().unwrap()), (fog_path.clone(), fog.to_bytes().unwrap())],
    );
    assert_eq!(world.map(map, |_, m| fog_textures(m)), ["base"]);
    let position = Vector3::new(3.0, 2.0, 10.0);
    world.set(map, EntityKind::MultiPlayerWall, "Position", position);
    world.set(map, EntityKind::FogVolume, "ColorMapName", "paint");
    assert_eq!(world.map(map, |_, m| fog_textures(m)), ["base", "paint"]);
    world.save();
    assert_eq!(Mpw::from_bytes(&world.bytes(&wall_path)).unwrap().panels[0].position, position);
    let saved = Fvb::from_bytes(&world.bytes(&fog_path)).unwrap();
    assert_eq!(saved.version, 2);
    assert_eq!(saved.volumes[0].color_map_name.as_deref(), Some("paint"));
    assert_eq!(saved.volumes[0].guid, [9; 16]);
}

#[test]
fn a_version_one_fog_volume_does_not_silently_drop_a_new_colour_texture() {
    let map = "m60_40_40_00";
    let path = format!("map/m60/{map}/{map}_0000.fvb");
    let original = Fvb { version: 1, volumes: vec![Volume::default()] }.to_bytes().unwrap();
    let world = World::new(ProjectType::ER, &[map], vec![(path.clone(), original.clone())]);
    world.set(map, EntityKind::FogVolume, "ColorMapName", "paint");
    let report = save_maps(&world.cx(), None).unwrap();
    assert_eq!(report.failed.len(), 1);
    assert_eq!(world.bytes(&path), original);
    assert!(world.map(map, |p, m| m.docs().any(|id| p.documents().is_unsaved(id))));
    world.undo();
    world.set(map, EntityKind::FogVolume, "HeightMapName", "height");
    world.save();
    let saved = Fvb::from_bytes(&world.bytes(&path)).unwrap();
    assert_eq!(saved.version, 1);
    assert_eq!(saved.volumes[0].height_map_name.as_deref(), Some("height"));
}

#[test]
fn mission_area_reassembles_its_edges_and_expands_undersized_bounds() {
    let path = format!("map/{MAP}/{MAP}.msld");
    let mut msld = Msld {
        hash: 0x4527,
        areas: vec![Area { edges: vec![Edge::default()], ..Default::default() }, Area::default()],
        ..Default::default()
    };
    let world = World::new(ProjectType::AC6, &[MAP], vec![(path.clone(), msld.to_bytes().unwrap())]);
    world.set(MAP, EntityKind::MapLimitEdge, "Height", 32.0f32);
    world.save();
    msld.areas[0].edges[0].height = 32.0;
    msld.areas[0].expand_bounds_to_edges(0.01);
    assert_eq!(Msld::from_bytes(&world.bytes(&path)).unwrap(), msld);
}

#[test]
fn ds2_split_archives_share_lighting_data_and_keep_the_other_members() {
    let mut gi = Bxf4::default();
    let atlas = Btab { big_endian: false, long_format: false, entries: vec![BtabEntry::default()] };
    let probes = Btpb { version: BtpbVersion::DarkSouls2LE, groups: vec![Group::default()], ..Default::default() };
    gi.files.push(file(0, "atlasinfo.btab.dcx", atlas.to_bytes().unwrap()));
    gi.files.push(file(1, "pointcloud.btpb.dcx", probes.to_bytes().unwrap()));
    gi.files.push(file(2, "keep", vec![3, 4]));
    let mut map = Bxf4::default();
    let acb = Acb {
        assets: vec![Asset { absolute_path: "a".into(), relative_path: "b".into(), kind: AssetKind::General }],
        ..Default::default()
    };
    map.files.push(file(0, "configuration.acb", acb.to_bytes().unwrap()));
    map.files.push(file(1, "keep", vec![9]));
    let path = |kind: &str| format!("model/map/{MAP}.{kind}");
    let (gih, gid) = gi.write().unwrap();
    let (mh, md) = map.write().unwrap();
    let world = World::new(
        ProjectType::DS2,
        &[MAP],
        vec![(path("gibhd"), gih), (path("gibdt"), gid), (path("mapbhd"), mh), (path("mapbdt"), md)],
    );
    world.set(MAP, EntityKind::LightAtlas, "AtlasID", 42i32);
    world.set(MAP, EntityKind::LightProbeVolume, "Unk10", 8i32);
    world.set(MAP, EntityKind::AssetConfiguration, "RelativePath", "new");
    world.save();
    let read = |family: &str| {
        Bxf4::read(&world.bytes(&path(&format!("{family}bhd"))), &world.bytes(&path(&format!("{family}bdt")))).unwrap()
    };
    let gi = read("gi");
    assert_eq!(Btab::from_bytes(&gi.files[0].bytes).unwrap().entries[0].atlas_id, 42);
    assert_eq!(Btpb::from_bytes(&gi.files[1].bytes).unwrap().groups[0].unk10, 8);
    assert_eq!(gi.files[2].bytes, [3, 4]);
    let map = read("map");
    assert_eq!(Acb::from_bytes(&map.files[0].bytes).unwrap().assets[0].relative_path, "new");
    assert_eq!(map.files[1].bytes, [9]);
}
