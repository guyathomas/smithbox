//! Synthetic MSB, model, collision, wall, edge and grass files shared by the viewport tests.
use super::*;
use base64::prelude::{Engine, BASE64_STANDARD};
use sb_assets::flver::flver2::*;
use sb_assets::flver::*;
use sb_mapfiles::Grass;

/// A triangle from (0, 0, 0) to (2, 2, 0)
fn triangle() -> Flver2 {
    let member = |r#type, semantic| LayoutMember { r#type, semantic, ..LayoutMember::default() };
    let layout =
        vec![member(LayoutType::Float3, LayoutSemantic::Position), member(LayoutType::UByte4, LayoutSemantic::Normal)];
    let vertex =
        |x: f32, y: f32| Vertex { position: Vector3::new(x, y, 0.0), normal: Vector3::UNIT_Z, ..Vertex::default() };
    Flver2 {
        header: Header { version: 0x2001A, ..Header::default() },
        materials: vec![Material { name: "Stone".into(), mtd: "N:\\Stone.mtd".into(), ..Material::default() }],
        nodes: vec![Node { name: "Root".into(), scale: Vector3::ONE, ..Node::default() }],
        meshes: vec![Mesh {
            face_sets: vec![FaceSet { indices: vec![0, 1, 2], ..FaceSet::default() }],
            vertex_buffers: vec![VertexBuffer::default()],
            vertices: vec![vertex(0.0, 0.0), vertex(2.0, 0.0), vertex(0.0, 2.0)],
            bounding_box: Some(BoundingBoxes::default()),
            ..Mesh::default()
        }],
        buffer_layouts: vec![BufferLayout(layout)],
        skeletons: Some(SkeletonSet::default()),
        ..Flver2::default()
    }
}

/// `more` has what else is in the binder.
fn model_file(folder: &str, name: &str, more: Option<(&str, Vec<u8>)>) -> Vec<u8> {
    let path = format!("N:\\NTC\\data\\Target\\INTERROOT_win64\\{folder}\\{name}\\{name}.flver");
    let file = BinderFile::new(FileFlags::FLAG1, 200, Some(path), triangle().to_bytes().unwrap());
    let more = more.map(|(end, bytes)| BinderFile::new(FileFlags::FLAG1, 400, Some(format!("{name}.{end}")), bytes));
    let files = [file].into_iter().chain(more).collect();
    Bnd4 { files, version: "07D7R6".to_owned(), ..Bnd4::default() }.to_bytes().unwrap()
}

pub(super) fn shape(name: &str) -> Vec<u8> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-collision/tests/fixtures/shapes");
    fs::read(folder.join(name)).unwrap()
}

/// 000100 is in both layers, and 000300 only in the low one
fn collision_files() -> Vec<(String, Vec<u8>)> {
    let layer = |letter: char, names: &[&str]| {
        let file = |(id, name): (i32, &&str)| {
            let name = format!("{MAP}\\{letter}10_00_00_00_{name}.hkx.dcx");
            BinderFile::new(FileFlags::FLAG1, id, Some(name), shape("sdt.hkx"))
        };
        let files = (0..).zip(names).map(file).collect();
        let (header, data) = Bxf4 { files, ..Bxf4::default() }.write().unwrap();
        let path = format!("map/{MAP}/{letter}10_00_00_00.hkx");
        [(format!("{path}bhd"), header), (format!("{path}bdt"), data)]
    };
    [layer('l', &["000100", "000300"]), layer('h', &["000100"])].concat()
}

/// A square of ten metres
fn grass() -> Grass {
    let vertex = |x: f32, z: f32| {
        let grass_densities = [0.5, 0.0, 1.0, 0.0, 0.0, 0.0];
        sb_mapfiles::grass::Vertex { position: Vector3::new(x, 0.0, z), grass_densities }
    };
    let face = |[a, b, c]: [i32; 3]| sb_mapfiles::grass::Face {
        vertex_index_a: a,
        vertex_index_b: b,
        vertex_index_c: c,
        normal: Vector3::UNIT_Y,
    };
    Grass {
        vertices: vec![vertex(0.0, 0.0), vertex(10.0, 0.0), vertex(0.0, 10.0), vertex(10.0, 10.0)],
        faces: vec![face([0, 1, 2]), face([2, 1, 3])],
        ..Grass::default()
    }
}

fn of_csharp(file: &str, field: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dressing").join(file);
    let values: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    BASE64_STANDARD.decode(values[field].as_str().unwrap()).unwrap()
}

pub(super) fn edge() -> Vec<u8> {
    of_csharp("edges.json", "File")
}

/// The marks on the collision, and the edges of it
fn sekiro_files() -> Vec<(String, Vec<u8>)> {
    let pair = |kind: &str, files: Vec<(String, Vec<u8>)>| {
        let file = |(id, (name, bytes))| BinderFile::new(FileFlags::FLAG1, id, Some(name), bytes);
        let files = (0..).zip(files).map(file).collect();
        let (header, data) = Bxf4 { files, ..Bxf4::default() }.write().unwrap();
        let path = format!("map/{MAP}/{MAP}.{kind}");
        [(format!("{path}bhd"), header), (format!("{path}bdt"), data)]
    };
    let walls = vec![
        ("h000100.wall.dcx".to_owned(), of_csharp("walls.json", "Wall")),
        ("h000100.nojumpwall.dcx".to_owned(), of_csharp("walls.json", "NoJump")),
    ];
    [pair("wall", walls), pair("edge", vec![(format!("{MAP}_000100.edge.dcx"), edge())])].concat()
}

pub(super) fn with_card(gpu: &TestGpu) -> (World, DocId) {
    let mut map = MapFile::new(ProjectType::SDT).unwrap();
    let at = |x: f32| ("Position", Vector3::new(x, 0.0, 0.0).into());
    for (kind, name, model, x) in [
        ("MapPiece", "m000100", "m000100", 10.0),
        ("Object", "o000100_0000", "o000100", 20.0),
        ("Object", "o000100_0001", "o000100", 30.0),
        ("Enemy", "c9999_0000", "c9999", 40.0),
        ("Collision", "h000100", "h000100", 0.0),
        ("Collision", "h000300", "h000300", 0.0),
    ] {
        let mut values = vec![("ModelName", Value::String(model.to_owned())), at(x)];
        if kind == "MapPiece" {
            values.push(("GrassConfigStruct.GrassTypeParamID0", Value::I32(8)));
            values.push(("GrassConfigStruct.GrassTypeParamID2", Value::I32(7)));
        }
        add(map.parts_mut(), kind, name, values);
    }
    add(map.regions_mut(), "Other", "Place", vec![at(50.0)]);
    for (kind, name) in [("SFX", "A"), ("SFX", "B"), ("EnvironmentMapEffectBox", "C")] {
        add(map.regions_mut(), kind, name, vec![]);
    }
    map.rebuild_models(MAP);
    let mut files = vec![
        msb(MAP, &map),
        (
            format!("map/{MAP}/{MAP}_000100.mapbnd.dcx"),
            model_file("map", &format!("{MAP}_000100"), Some(("grass", grass().to_bytes().unwrap()))),
        ),
        ("obj/o000100.objbnd.dcx".to_owned(), model_file("obj", "o000100", Some(("edge", edge())))),
    ];
    for name in ["o000200", "o000201"] {
        files.push((format!("obj/{name}.objbnd.dcx"), model_file("obj", name, None)));
    }
    files.extend(collision_files());
    files.extend(sekiro_files());
    world_with(gpu, ProjectType::SDT, &files)
}

pub(super) fn world_with(gpu: &TestGpu, game: ProjectType, files: &[(String, Vec<u8>)]) -> (World, DocId) {
    let world = world_of(gpu, game, files);
    let map = load(&world, MAP);
    (world, map)
}
