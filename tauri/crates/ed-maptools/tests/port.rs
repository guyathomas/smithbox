use ed_maptools::port;
use port::{
    config::{rank, Config, HitFilter, Surfaces},
    game, geometry,
    layout::Layouts,
    manifest::{Groups, Manifest},
    pair::PortPair,
};
use sb_assets::flver::{flver2::*, BufferLayout, LayoutMember, LayoutSemantic, LayoutType, Node, Vertex, VertexColor};
use sb_contract::ProjectType::*;
use sb_io::{SoulsFile, Vector3};
use serde_json::{json, Value};

#[test]
fn routes_and_shipped_layouts() {
    let ids = PortPair::all(ER).map(|p| p.id).collect::<Vec<_>>();
    assert_eq!(ids, ["DS3_ER", "NR_ER", "DB_NT_ER", "SDT_ER", "BB_ER", "DS1R_ER"]);
    assert_eq!(PortPair::all(NR).count(), 1);
    assert!(PortPair::for_games(ER, DS3).is_err());
    for p in PortPair::all(ER).chain(PortPair::all(NR)) {
        let hits: Surfaces = p.config("HitMaterials.json").unwrap();
        if p.source == DS3 {
            assert_eq!(hits.map(246), (245, false));
            assert_eq!(hits.map(742), (700, true));
        }
        if matches!(p.source, NR | ER | DB_NT) {
            let donors: Layouts = p.config("Layouts.json").unwrap();
            assert!(!donors.shaders.is_empty());
            donors.default_gx.list().unwrap();
            for donor in donors.shaders.values() {
                if let Some(gx) = &donor.gx {
                    gx.list().unwrap();
                }
            }
        } else {
            let config: Config = p.config("Materials.json").unwrap();
            let mut model = Flver2::default();
            config.model.apply(&mut model).unwrap();
            assert_eq!(model.header.version, 0x2001a);
            for (key, shader) in &config.shaders {
                for value in &shader.params {
                    value.param().unwrap();
                }
                let donor = config.donor(key).unwrap();
                donor.gx.list().unwrap();
                for slot in &donor.textures {
                    slot.texture().unwrap();
                }
            }
            if p.source == DS3 {
                assert_eq!(config.rule("M[A]_Grass", false).unwrap().id, "grass-albedo");
            }
        }
    }
}

#[test]
fn source_lists_include_shared_bloodborne_folders_and_loose_legacy_pieces() {
    let w = support::World::new();
    let mut input = scanned(&w);
    input.kind = BB;
    input.paths = [
        "/map/mapstudio/m23_00_00_01.msb.dcx".into(),
        "/map/m23_00_00_00/m23_00_00_00_000010.flver.dcx".into(),
        "/map/mapstudio/m24_00_00_01.msb.dcx".into(),
    ]
    .into();
    assert_eq!(input.maps(true), ["m23_00_00_01"]);
    assert_eq!(input.model_map_id("m23_00_00_01").as_deref(), Some("m23_00_00_00"));
    assert!(input.maps(false).is_empty(), "a target still requires a binder template");

    input.kind = DS1R;
    input.paths = ["/map/mapstudio/m10_00_00_00.msb".into(), "/map/m10_00_00_00/m2080b0a10.flver.dcx".into()].into();
    assert_eq!(input.maps(true), ["m10_00_00_00"]);
}

fn scanned(w: &support::World) -> game::Game {
    use sb_contract::TaskContext;
    use sb_project::project_model::ProjectModel;
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let model = cx.read(|p| Ok(p.parts.get::<ProjectModel>()?.clone())).unwrap();
    game::Game::from_model(&cx, &model).unwrap()
}

#[test]
fn split_port_inputs_cannot_mix_a_header_and_data_from_different_saves() {
    use sb_containers::{binder::FileFlags, BinderFile, Bxf4};
    use sb_project::vfs::VfsPath;

    let header = VfsPath::new("/map/test.hkxbhd").unwrap();
    let data = VfsPath::new("/map/test.hkxbdt").unwrap();
    let w = support::World::with_project(ER, |project| {
        let files = vec![BinderFile::new(FileFlags::FLAG1, 0, Some("piece.hkx".into()), vec![1, 2, 3])];
        let (head, body) = Bxf4 { files, ..Default::default() }.write().unwrap();
        std::fs::write(project.join(header.relative()), head).unwrap();
        std::fs::write(project.join(data.relative()), body).unwrap();
    });
    let input = scanned(&w);
    let save = input.files.reserve(std::slice::from_ref(&header));
    let other = input.files.reserve(std::slice::from_ref(&data));
    save.run(|| {
        assert!(input.split(header.as_str()).is_err());
        assert!(input.bxf(header.as_str()).is_err());
    });
    drop(other);
    save.run(|| {
        assert_eq!(input.split(header.as_str()).unwrap()[0].bytes, [1, 2, 3]);
        assert_eq!(input.bxf(header.as_str()).unwrap().files[0].bytes, [1, 2, 3]);
    });
}

#[test]
fn a_collision_port_refreshes_the_havok_list_and_refuses_open_documents() {
    use ed_havok::bank::{open_binder, open_file, Category, HavokBank};
    use port::stage::Stage;
    use sb_containers::{binder::FileFlags, BinderFile, Bxf4};
    use sb_contract::{ErrorCode, TaskContext};
    use sb_project::vfs::VfsPath;

    let header = VfsPath::new("/map/h10_00_00_00.hkxbhd").unwrap();
    let data = VfsPath::new("/map/h10_00_00_00.hkxbdt").unwrap();
    let file = |id, name: &str| {
        BinderFile::new(
            FileFlags::FLAG1,
            id,
            Some(name.into()),
            include_bytes!("../../sb-collision/tests/fixtures/shapes/er_new.hkx").to_vec(),
        )
    };
    let w = support::World::with_project(ER, |project| {
        let files = vec![file(1, "kept.hkx"), file(2, "old.hkx")];
        let (head, body) = Bxf4 { files, ..Default::default() }.write().unwrap();
        std::fs::write(project.join(header.relative()), head).unwrap();
        std::fs::write(project.join(data.relative()), body).unwrap();
    });
    let cx = TaskContext::detached(&w.host, Some(w.id));
    open_binder(&cx, None, Category::Map_Collision, &header).unwrap();
    let list = || {
        cx.read(|p| {
            let binder = p.parts.get::<HavokBank>()?.binder(&header).unwrap();
            Ok(binder.all_files().map(|f| (f.name.to_string(), f.uid)).collect::<Vec<_>>())
        })
        .unwrap()
    };
    let before = list();
    let save = |files| {
        let output = scanned(&w);
        let mut stage = Stage::default();
        let binder = Bxf4 { files, ..Default::default() };
        let (head, body) = binder.write()?;
        stage.split(&output, header.as_str(), head, body, &binder.files)?;
        stage.publish(&cx, &request(), PortPair::for_games(DS3, ER)?, &output, Manifest::default(), None)
    };
    save(vec![file(3, "new.hkx"), file(1, "kept.hkx")]).unwrap();
    let after = list();
    assert_eq!(after.len(), 2);
    assert_eq!(after[0].0, "new.hkx");
    assert_eq!(after[1], before[0]);
    open_file(&cx, None, after[1].1).unwrap();
    let read = || scanned(&w).split(header.as_str()).unwrap();
    let disk = read();
    let err = save(vec![file(4, "replacement.hkx")]).unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict, "{err}");
    assert!(err.message.contains("Havok"), "{err}");
    assert_eq!(read(), disk);
    assert_eq!(list(), after);
}

#[test]
fn an_edited_havok_asset_list_blocks_replacement_even_with_no_open_files() {
    use ed_havok::bank::{open_binder, Category, HavokBank, SavedHavokBinder};
    use sb_containers::{BinderFile, Bnd4};
    use sb_contract::{ErrorCode, TaskContext};
    use sb_edit::Edit;
    use sb_project::vfs::VfsPath;

    let path = VfsPath::new("/asset/aeg/aeg900/aeg900_000_h.geomhkxbnd.dcx").unwrap();
    let bundle =
        Bnd4 { files: vec![BinderFile { name: Some("asset.hkx".into()), ..Default::default() }], ..Default::default() };
    let w = support::World::with_project(ER, |project| {
        let target = project.join(path.relative());
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(target, bundle.to_bytes().unwrap()).unwrap();
    });
    let cx = TaskContext::detached(&w.host, Some(w.id));
    open_binder(&cx, None, Category::Asset_Collision, &path).unwrap();
    let replacement = SavedHavokBinder::new(path.clone(), &bundle.files);
    cx.edit(|p| {
        replacement.check(p)?;
        let id = p.parts.get::<HavokBank>()?.binder(&path).unwrap().id;
        p.mark_unsaved(id);
        assert_eq!(replacement.check(p).unwrap_err().code, ErrorCode::Conflict);
        Ok(())
    })
    .unwrap();
}

#[test]
fn manifest_keeps_allocations_across_maps_and_rotates_full_groups() {
    let old = json!({"AetGroup":100,"AetIds":{"STONE":5},"Models":{"asset|o1000":"AEG800_999","m10_00_00_00|m123456":"123456"}});
    let mut manifest = Manifest::read(&serde_json::to_vec(&old).unwrap()).unwrap();
    let paths = ["/asset/aet/aet101/aet101_055.tpf.dcx".to_owned()];
    let tex = Groups::new(100, "/asset/aet/aet", &paths);
    assert_eq!(manifest.texture(&tex, "stone", "a").unwrap(), "AET100_005_a");
    for i in 0..1000 {
        if i != 5 {
            manifest.aet_ids.insert(format!("filled{i}"), 100_000 + i);
        }
    }
    assert_eq!(manifest.texture(&tex, "sand", "n").unwrap(), "AET102_000_n");
    let assets = Groups::new(800, "/asset/aeg/aeg", &paths);
    assert_eq!(manifest.asset(&assets, "asset|", "o1000").unwrap(), "AEG800_999");
    assert_eq!(manifest.asset(&assets, "asset|", "o1001").unwrap(), "AEG800_000");
    let target = "m10_00_00_00";
    let source = "m12_00_00_00";
    assert_eq!(manifest.model_number(target, source, "m123456", |_| false).unwrap(), "900000");
    assert_eq!(manifest.model_number(target, source, "h123456", |_| false).unwrap(), "123456");
    assert_eq!(manifest.model_number(target, source, "m123456", |_| true).unwrap(), "900000");
    assert_eq!(manifest.model_number(target, "m11_00_00_00", "m123456", |s| s == "900001").unwrap(), "900002");
    manifest.record(target, "parts", ["Wall".into(), "Wall".into(), "".into()]);
    assert_eq!(manifest.cleared["m10_00_00_00|parts"], ["Wall"]);
    let bytes = serde_json::to_vec_pretty(&manifest).unwrap();
    assert_eq!(Manifest::read(&bytes).unwrap(), manifest);
    assert!(Manifest::read(br#"{"Models":{"asset|o1000":"../AEG800_999"}}"#).is_err());
    assert!(game::map_id(target));
    assert!(!game::map_id("m10_00_../00"));
    assert_eq!(game::instance("m001001_0023"), Some(23));
}

#[test]
fn csharp_role_and_collision_filter_fixtures() {
    let data: Value = serde_json::from_slice(include_bytes!("fixtures/port/filters.json")).unwrap();
    let roles = data["roles"].as_array().unwrap();
    let found = rank(roles.iter().map(|row| row["Type"].as_str().unwrap()));
    for ((role, rank), expected) in found.into_iter().zip(roles) {
        assert_eq!(role, expected["Role"]);
        assert_eq!(rank, expected["Rank"]);
    }
    let mut filter = HitFilter::default();
    for (id, target) in data["mapped"].as_array().unwrap().iter().enumerate() {
        assert_eq!(filter.er(id as u8), *target);
    }
    assert_eq!(filter.summary(), data["summary"]);
}

#[test]
fn ds1_node_space_and_strip_and_blend_weights() {
    let vertices = (0..4)
        .map(|i| Vertex {
            position: Vector3::new(i as f32, 0., 1.),
            normal: Vector3::UNIT_Y,
            colors: vec![VertexColor { a: 0.25, ..Default::default() }],
            ..Default::default()
        })
        .collect();
    let mut model = Flver2 {
        nodes: vec![Node {
            name: "root".into(),
            translation: Vector3::UNIT_Y,
            scale: Vector3::ONE,
            ..Default::default()
        }],
        materials: vec![Material {
            textures: vec![Texture { param_name: "g_Diffuse_2".into(), path: "a.dds".into(), ..Default::default() }],
            ..Default::default()
        }],
        meshes: vec![Mesh {
            vertices,
            node_index: 0,
            material_index: 0,
            vertex_buffers: vec![VertexBuffer::new(0)],
            face_sets: vec![FaceSet { indices: vec![0, 1, 2, 3], triangle_strip: true, ..Default::default() }],
            ..Default::default()
        }],
        buffer_layouts: vec![BufferLayout(vec![LayoutMember::new(LayoutType::Color, LayoutSemantic::VertexColor, 0)])],
        ..Default::default()
    };
    geometry::prepare_ds1(&mut model, false);
    let mesh = &model.meshes[0];
    assert_eq!(mesh.vertices[1].position, Vector3::ONE);
    assert_eq!(mesh.vertices[1].uvs[0].x, 0.25);
    assert_eq!(mesh.vertices[1].colors[0].a, 1.);
    assert_eq!(mesh.face_sets[0].indices.len(), 6);
    assert_eq!(mesh.face_sets[0].unk06, 1);
    assert!(!mesh.face_sets[0].triangle_strip);
    assert_eq!(model.nodes[0].translation, Vector3::ZERO);
    assert_eq!(model.header.bounding_box_max, Vector3::new(3., 1., 1.));
    assert_eq!(geometry::normalize(&mut model), 0);
}

#[test]
fn er_skinned_and_rigid_nodes_keep_different_face_set_counts() {
    let mut model = Flver2::from_bytes(include_bytes!("fixtures/port/er.flver")).unwrap();
    model.nodes.push(Node::default());
    let mesh = &mut model.meshes[0];
    mesh.vertices[0].normal_w = 1;
    mesh.bone_indices.push(0);
    mesh.face_sets[0].unk06 = 42;
    assert!(geometry::normalize(&mut model) >= 3);
    assert_eq!(model.meshes[0].face_sets[0].unk06, 2);
    assert!(model.meshes[0].bone_indices.is_empty());
    assert_eq!(model.nodes[1].flags & (Node::BONE | Node::MESH), Node::BONE | Node::MESH);
    assert_eq!(geometry::normalize(&mut model), 0);
}

#[test]
fn ds3_piece_and_matbin_match_reference() {
    use port::pieces::{vertex, Pieces};

    let config = PortPair::for_games(DS3, ER).unwrap().config("Materials.json").unwrap();
    let mut manifest = Manifest::default();
    let mut pieces = Pieces::new(config, "m12_01_00_00", &mut manifest, &Default::default()).unwrap();
    let source = pieces.read_source(include_bytes!("fixtures/port/ds3.flver"), false).unwrap();
    let mut model = source.clone();
    let fixes = pieces.convert(&mut manifest, &mut model, "m10_00_00_00_000010", "m12_01_00_00_900000", None).unwrap();
    geometry::normalize(&mut model);
    let bytes = model.to_bytes().unwrap();
    let decoded = Flver2::from_bytes(&bytes).unwrap();
    vertex::check(&source, &decoded, &fixes).unwrap();
    assert_eq!(manifest, Manifest::read(include_bytes!("fixtures/port/ds3-manifest.json")).unwrap());
    assert_eq!(pieces.product.matbins.len(), 1);
    let mat = pieces.product.matbins.values().next().unwrap();
    let info: Value = serde_json::from_slice(include_bytes!("fixtures/port/piece.json")).unwrap();
    assert_eq!(json!({"Name": mat.name, "Shader": mat.shader, "Binder": mat.binder}), info);
    let expected = include_bytes!("fixtures/port/er.flver");
    assert_eq!(decoded, Flver2::from_bytes(expected).unwrap());
    assert_eq!(&bytes, expected);
    assert_eq!(&mat.material.to_bytes().unwrap(), include_bytes!("fixtures/port/stone.matbin"));
}

#[test]
fn er_and_nightreign_layouts_match_in_both_directions() {
    let mut bytes = &include_bytes!("fixtures/port/er.flver")[..];
    for (from, to, expected) in [
        (ER, NR, &include_bytes!("fixtures/port/nr.flver")[..]),
        (NR, ER, &include_bytes!("fixtures/port/er-again.flver")[..]),
    ] {
        let lay: Layouts = PortPair::for_games(from, to).unwrap().config("Layouts.json").unwrap();
        let mut model = Flver2::from_bytes(bytes).unwrap();
        let mut notes = Default::default();
        lay.convert(&mut model, to == NR, false, |_| Some("M[AMSN_V]".into()), &mut notes).unwrap();
        let actual = model.to_bytes().unwrap();
        assert_eq!(Flver2::from_bytes(&actual).unwrap(), Flver2::from_bytes(expected).unwrap());
        assert_eq!(actual, expected);
        bytes = expected;
    }
}

#[test]
fn generic_layout_moves_rigid_asset_bindings_between_games() {
    let mut model = Flver2::from_bytes(include_bytes!("fixtures/port/er.flver")).unwrap();
    model.skeletons = None;
    model.meshes[0].vertices[0].normal_w = 4;
    let mut notes = Default::default();
    for (from, to) in [(ER, NR), (NR, ER)] {
        let lay: Layouts = PortPair::for_games(from, to).unwrap().config("Layouts.json").unwrap();
        lay.convert(&mut model, to == NR, true, |_| None, &mut notes).unwrap();
        model = Flver2::from_bytes(&model.to_bytes().unwrap()).unwrap();
        let v = &model.meshes[0].vertices[0];
        assert!(model.skeletons.is_some());
        if to == NR {
            assert_eq!(v.normal_w, 0);
            assert_eq!(&v.bone_indices[..2], &[4, 4]);
        } else {
            assert_eq!(v.normal_w, 4);
        }
    }
}

#[test]
fn sdt_graph_mask_up_direction_and_sampler_ids_match_reference() {
    use port::{
        pieces::{sdt, Pieces},
        textures::Kind,
    };
    use sb_assets::mtd::Mtd;

    let config = PortPair::for_games(SDT, ER).unwrap().config("Materials.json").unwrap();
    let mut manifest = Manifest::default();
    let mut pieces = Pieces::new(config, "m12_01_00_00", &mut manifest, &Default::default()).unwrap();
    pieces.sdt = true;
    pieces.mtds.insert("paint".into(), Mtd::from_bytes(include_bytes!("fixtures/port/graph.mtd")).unwrap());
    let source = pieces.read_source(include_bytes!("fixtures/port/sdt.flver"), false).unwrap();
    let mut model = source.clone();
    pieces.convert(&mut manifest, &mut model, "m10_00_00_00_000010", "m12_01_00_00_900000", None).unwrap();
    let bytes = model.to_bytes().unwrap();
    sdt::check(&source, &Flver2::from_bytes(&bytes).unwrap()).unwrap();
    assert_eq!(pieces.product.counts["multiple-three"], 1);
    assert_eq!(manifest, Manifest::read(include_bytes!("fixtures/port/sdt-manifest.json")).unwrap());
    assert_eq!(pieces.product.jobs["AET100_005_1m"].kind, Kind::Channel { weights: [1., 0.125, 0.75], curve: 3. });
    let generated = pieces.product.matbins.values().next().unwrap();
    assert_eq!(generated.material.to_bytes().unwrap(), &include_bytes!("fixtures/port/paint.matbin")[..]);
    assert_eq!(bytes, &include_bytes!("fixtures/port/sdt-er.flver")[..]);
}

#[test]
fn er_nr_material_chooses_a_normal_from_the_albedo_container() {
    use port::ernr::materials::{Catalog, Materials};
    use sb_assets::matbin::Matbin;
    let mut manifest = Manifest::default();
    let mut source = Catalog::default();
    source.insert("stone.matbin", Matbin::from_bytes(include_bytes!("fixtures/port/source.matbin")).unwrap());
    let mut target = Catalog::default();
    target.insert("rock.matbin", Matbin::from_bytes(include_bytes!("fixtures/port/donor.matbin")).unwrap());
    let paths = ["/asset/aet/aet900/aet900_102.tpf.dcx".to_owned()].into_iter().collect();
    let mut materials =
        Materials::new(PortPair::for_games(ER, NR).unwrap(), source, target, &paths, &mut manifest).unwrap();
    let path = materials.port(&mut manifest, "stone.matxml").unwrap().unwrap();
    assert_eq!(materials.port(&mut manifest, "STONE.matxml").unwrap().as_ref(), Some(&path));
    assert_eq!(manifest, Manifest::read(include_bytes!("fixtures/port/nr-manifest.json")).unwrap());
    let m = &materials.product.matbins["stone_er"].material;
    assert_eq!(m.samplers[1].path, "AET901_000_n.tif");
    assert_eq!(m.to_bytes().unwrap(), &include_bytes!("fixtures/port/target.matbin")[..]);
}

#[test]
fn compressed_mip_tails_keep_exact_bytes_and_reject_truncation() {
    use port::textures::{aet_path, codec::low_mips};
    use sb_assets::tpf::Dds;
    use std::sync::Arc;
    let mut dds =
        Dds { dw_width: 8, dw_height: 8, dw_mip_map_count: 4, dw_pitch_or_linear_size: 32, ..Default::default() };
    dds.ddspf.dw_flags = 4;
    dds.ddspf.dw_four_cc = "DXT1".into();
    let payload = (0..56u8).collect::<Vec<_>>();
    let bytes: Arc<[u8]> = dds.write(&payload).unwrap().into();
    let retained = low_mips(&bytes, 4).unwrap().unwrap();
    let header = Dds::from_bytes(&retained).unwrap();
    assert_eq!(
        (header.dw_width, header.dw_height, header.dw_mip_map_count, header.dw_pitch_or_linear_size),
        (4, 4, 3, 8)
    );
    assert_eq!(&retained[header.data_offset()..], &payload[32..]);
    let short = Arc::<[u8]>::from(&bytes[..bytes.len() - 1]);
    assert!(low_mips(&short, 4).is_err());
    assert!(low_mips(&short, 8).is_err());
    assert!(aet_path("AET1", true).is_err());
    assert!(aet_path("AET123_456/../", false).is_err());
    assert_eq!(aet_path("AET123_456", true).unwrap(), "/asset/aet/aet123/aet123_456_l.tpf.dcx");
}

#[test]
fn legacy_collision_layers_rebuild_and_remap_surfaces() {
    use port::collision::{mesh, profile};
    use sb_havok::HavokDocument;
    let read = |kind, name: &str| {
        let data = std::fs::read(format!("../sb-collision/tests/fixtures/shapes/{name}_new.hkx")).unwrap();
        HavokDocument::read(&data, profile(kind).unwrap(), None).unwrap()
    };
    let template = read(ER, "er");
    for (kind, name) in [(DS3, "ds3"), (DS1R, "ds1r"), (BB, "bb"), (SDT, "sdt")] {
        let source = read(kind, name);
        let input = mesh::Mesh::read(&source, kind != SDT).unwrap();
        let before = input.materials[0] % 100;
        let after = (before + 1) % 100;
        let mut surfaces = Surfaces::default();
        surfaces.needs_new_row.insert(before, after);
        let built = mesh::convert(&source, &template, "900123", &surfaces, kind != SDT).unwrap();
        assert!(!built.copied, "{name}");
        assert_eq!(built.triangles, input.materials.len());
        assert!(built.rows[&before] > 0);
        let back = HavokDocument::read(&built.bytes, profile(ER).unwrap(), None).unwrap();
        let bodies = sb_hkgeom::collision::bodies(&back.objects).unwrap();
        assert_eq!(bodies.len(), 1);
        assert!(bodies[0].name.as_ref().unwrap().ends_with("900123"));
        assert!(mesh::Mesh::read(&back, false).unwrap().materials.iter().all(|m| m % 100 != before));
    }
}

#[test]
fn er_collision_preserves_compressed_mesh_and_body_placement() {
    use port::collision::{mesh, profile};
    use sb_havok::HavokDocument;
    let source = HavokDocument::read(
        include_bytes!("../../sb-collision/tests/fixtures/shapes/er_new.hkx"),
        profile(ER).unwrap(),
        None,
    )
    .unwrap();
    let original = mesh::Mesh::read(&source, false).unwrap();
    let mut surfaces = Surfaces::default();
    let from = original.materials[0] % 100;
    surfaces.remap.insert(from, (from + 1) % 100);
    let built = mesh::convert(&source, &source, "900999", &surfaces, false).unwrap();
    assert!(built.copied);
    let back = HavokDocument::read(&built.bytes, profile(ER).unwrap(), None).unwrap();
    let readback = mesh::Mesh::read(&back, false).unwrap();
    assert_eq!(readback.vertices, original.vertices);
    assert_eq!(readback.materials, original.materials.iter().map(|m| surfaces.map(*m).0).collect::<Vec<_>>());
}

#[test]
fn physics_systems_match_dynamic_and_static_reference_bodies() {
    use port::{
        collision::profile,
        physics::{Physics, Templates},
    };
    use sb_havok::HavokDocument;
    use sb_hkgeom::collision::bodies;

    let read = |kind, name: &str| {
        let data = std::fs::read(format!("../sb-collision/tests/fixtures/shapes/{name}.hkx")).unwrap();
        HavokDocument::read(&data, profile(kind).unwrap(), None).unwrap()
    };
    let decode = |bytes: &[u8]| HavokDocument::read(bytes, profile(ER).unwrap(), None).unwrap();
    let templates = Templates {
        fixed: read(ER, "er_new"),
        dynamic: decode(include_bytes!("fixtures/port/er-asset.hkx")),
        archive: Default::default(),
        compression: sb_containers::DcxType::None,
    };
    for (kind, name) in [(DS3, "ds3"), (BB, "bb"), (DS1R, "ds1r_new")] {
        let game = PortPair::for_games(kind, ER).unwrap();
        let surfaces = game.config("HitMaterials.json").unwrap();
        let mut converter = Physics { templates: &templates, surfaces: &surfaces, notes: vec![] };
        let bytes = converter.convert(&read(kind, name), &|s| format!("fragment_{s}"), None, &[]).unwrap();
        let actual = decode(&bytes);
        let expected = decode(&std::fs::read(format!("tests/fixtures/port/{name}-asset.hkx")).unwrap());
        let summary = |doc: &HavokDocument| {
            bodies(&doc.objects)
                .unwrap()
                .into_iter()
                .map(|body| {
                    let data = body.at.record(&doc.objects).unwrap();
                    let shape = doc.objects.get(body.shape.unwrap()).unwrap();
                    (
                        body.name,
                        body.position,
                        body.orientation,
                        data.int::<u8>("motionType").unwrap(),
                        data.f32("mass").unwrap(),
                        shape.ty().identity.to_string(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(summary(&actual), summary(&expected), "{name}");
        let mut drag = std::collections::BTreeSet::new();
        for body in bodies(&actual.objects).unwrap() {
            if let Some(id) = body.at.record(&actual.objects).unwrap().pointer("dragProperties").unwrap() {
                assert!(drag.insert(id), "{name}");
            }
        }
    }
}

fn request() -> port::pair::PortRequest {
    port::pair::PortRequest {
        source: "source".into(),
        source_map: "m11_00_00_00".into(),
        target_map: "m10_00_00_00".into(),
        offset: [0.; 3],
        clear_target: true,
        collision: false,
        objects: false,
        breakables: false,
        light_shell: false,
    }
}

fn make<E: sb_msb::Entry>(kind: &str, name: &str) -> E {
    let mut entry = E::new_of(E::KINDS.iter().position(|k| k.name == kind).unwrap());
    entry.set_name(name.to_owned());
    entry
}

macro_rules! both {
    ($file:expr, |$v:ident| $e:block) => {
        match $file {
            sb_maps::read::MapFile::ER($v) => $e,
            sb_maps::read::MapFile::NR($v) => $e,
            _ => unreachable!(),
        }
    };
}

#[test]
fn clear_refuses_unrecoverable_project_changes_before_touching_the_target() {
    use port::{msb::clear::Cleanup, stage::Stage};
    use sb_fields::{set, Value};
    use sb_maps::read::MapFile;
    for pair in [PortPair::for_games(DS3, ER).unwrap(), PortPair::for_games(ER, NR).unwrap()] {
        let req = request();
        let mut original = MapFile::new(pair.target).unwrap();
        both!(&mut original, |m| {
            m.parts.entries.extend([make("Asset", "box"), make("Asset", "chest")]);
            m.events.entries.extend([make("Treasure", "owner"), make("Treasure", "loose")]);
            m.events.entries[0].part_name = Some("box".to_owned());
            set(&mut m.events.entries[1], "TreasurePartName", Value::from("box")).unwrap();
            let mut other = m.events.entries[0].clone();
            other.event_id = 73;
            m.events.entries.push(other);
        });
        let refuses = |edit: fn(&mut MapFile)| {
            let mut current = original.clone();
            edit(&mut current);
            let before = current.clone();
            let mut stage = Stage::default();
            let mut manifest = Manifest::default();
            let cleanup =
                Cleanup::new(&req, pair, &manifest, &Default::default(), &Default::default(), &Default::default());
            let err = cleanup.run(&req, &mut manifest, &mut stage, &mut current, &original).unwrap_err();
            assert_eq!(err.code, sb_contract::ErrorCode::Conflict, "{err}");
            assert!(err.message.contains("Clear Target"), "{err}");
            assert_eq!(current, before);
            assert!(stage.notes.is_empty() && manifest.cleared.is_empty());
        };
        refuses(|current| {
            both!(current, |m| {
                m.parts.entries[0].position.y += 1.;
            })
        });
        refuses(|current| {
            both!(current, |m| {
                m.events.entries[0].event_id = 34;
            })
        });
        refuses(|current| {
            both!(current, |m| {
                m.events.entries.pop();
            })
        });
        refuses(|current| {
            both!(current, |m| {
                let mut extra = m.events.entries[0].clone();
                extra.name = "project treasure".into();
                m.events.entries.push(extra);
            })
        });
        refuses(|current| {
            both!(current, |m| {
                set(&mut m.events.entries[1], "TreasurePartName", Value::from("chest")).unwrap();
            })
        });
        refuses(|current| {
            both!(current, |m| {
                set(&mut m.events.entries[1], "TreasurePartName", Value::Null).unwrap();
            })
        });
        refuses(|current| match current {
            MapFile::ER(m) => {
                m.regions.entries.push(make("Other", "project region"));
                m.regions.entries[0].activation_part_name = Some("box".into());
            }
            MapFile::NR(m) => {
                m.regions.entries.push(make("Other", "project region"));
                m.regions.entries[0].common_part_name = Some("box".into());
            }
            _ => unreachable!(),
        });
        if pair.target == NR {
            refuses(|current| {
                let MapFile::NR(m) = current else { unreachable!() };
                m.events.entries[0].type_index += 1;
            });
        }
    }
}

#[test]
fn clear_preserves_players_and_user_edits_and_restores_only_recorded_parts_and_empty_references() {
    use port::{msb::clear::Cleanup, stage::Stage};
    use sb_fields::{get, set, Value};
    use sb_maps::read::MapFile;
    for pair in [PortPair::for_games(DS3, ER).unwrap(), PortPair::for_games(ER, NR).unwrap()] {
        let mut req = request();
        let mut stage = Stage::default();
        let mut manifest = Manifest::default();
        manifest.model_number(&req.target_map, &req.source_map, "m222333", |_| false).unwrap();
        let cleanup =
            Cleanup::new(&req, pair, &manifest, &Default::default(), &Default::default(), &Default::default());
        let mut original = MapFile::new(pair.target).unwrap();
        both!(&mut original, |m| {
            m.models.entries.push(make("Asset", "AEG010_123"));
            m.parts.entries.extend([make("Asset", "box"), make("Player", "start"), make("Asset", "missing")]);
            m.parts.entries[0].model_name = Some("AEG010_123".to_owned());
            m.events.entries.extend([
                make("Treasure", "owner"),
                make("Treasure", "other"),
                make("Treasure", "modified"),
            ]);
            m.events.entries[0].part_name = Some("box".to_owned());
            let mut another = m.events.entries[0].clone();
            another.event_id = 73;
            m.events.entries.push(another);
            for event in &mut m.events.entries[1..] {
                set(event, "TreasurePartName", Value::from("box")).unwrap();
            }
        });
        let mut current = original.clone();
        both!(&mut current, |m| {
            m.parts.entries.pop();
            m.parts.entries.extend([make("Asset", "user"), make("MapPiece", "previous")]);
            m.parts.entries[3].model_name = Some("m222333".to_owned());
            m.models.entries.push(make("MapPiece", "m222333"));
            m.events.entries[1].event_id = 99;
        });
        if let MapFile::NR(m) = &mut current {
            m.parts.entries[0].type_index = 22;
        }
        cleanup.run(&req, &mut manifest, &mut stage, &mut current, &original).unwrap();
        assert_eq!(manifest.cleared["m10_00_00_00|parts"], ["box"]);
        assert_eq!(manifest.cleared["m10_00_00_00|events"], ["owner"]);
        both!(&mut current, |m| {
            assert_eq!(m.parts.entries.len(), 2);
            assert!(m.parts.find("start").is_some() && m.parts.find("user").is_some());
            assert!(m.models.find("m222333").is_none());
            m.models.entries.clear();
            assert_eq!(get(m.events.find("other").unwrap(), "TreasurePartName").unwrap(), Value::Null);
            set(&mut m.events.entries[1], "TreasurePartName", Value::from("user")).unwrap();
        });
        req.clear_target = false;
        cleanup.run(&req, &mut manifest, &mut stage, &mut current, &original).unwrap();
        assert!(manifest.cleared.is_empty());
        both!(&current, |m| {
            assert_eq!(m.parts.entries.len(), 3);
            assert!(m.parts.find("box").is_some() && m.parts.find("missing").is_none());
            assert!(m.models.find("AEG010_123").is_some());
            assert_eq!(m.events.find("owner").unwrap().part_name.as_deref(), Some("box"));
            assert_eq!(
                m.events.entries.iter().filter(|event| event.name == "owner").map(|e| e.event_id).collect::<Vec<_>>(),
                [m.events.find("owner").unwrap().event_id, 73]
            );
            assert_eq!(get(m.events.find("other").unwrap(), "TreasurePartName").unwrap(), Value::from("box"));
            assert_eq!(m.events.find("other").unwrap().event_id, 99);
            assert_eq!(get(m.events.find("modified").unwrap(), "TreasurePartName").unwrap(), Value::from("user"));
        });
    }
}

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/port", port::register);
}

#[path = "port/asset_rows.rs"]
mod asset_rows;
#[path = "port/placement.rs"]
mod placement;
mod support;
