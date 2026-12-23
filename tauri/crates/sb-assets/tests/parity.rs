//! Compares with fixtures written by the C# library (tauri/parity).

use sb_assets::flver::edge_geom::decompress_indexes;
use sb_assets::flver::{
    compute_bone_world_matrix, flver0::Flver0, flver2::Flver2, LayoutMember, LayoutSemantic, LayoutType, Node, Vertex,
    VertexColor, WriteQueue,
};
use sb_assets::tpf::{texture_format, Dds, DxgiFormat, HeaderDxt10, Platform, TexHeader, TexType, Texture};
use sb_assets::{Btab, Btl, Enfl, EnflEntry, Light, Matbin, Mtd, Tpf};
use sb_io::{Matrix4x4, Reader, Result, SoulsFile, Vector3, Vector4, Writer};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn json<T: DeserializeOwned>(name: &str) -> T {
    serde_json::from_slice(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// FNV-1a, as the generator has it.
fn hash(data: &[u8]) -> String {
    let hash = data.iter().fold(0xCBF29CE484222325u64, |hash, &b| (hash ^ u64::from(b)).wrapping_mul(0x100000001B3));
    format!("{hash:016x}")
}

fn outcome(result: Result<Vec<u8>>) -> String {
    result.map_or("error".into(), |data| format!("{} {}", data.len(), hash(&data)))
}

fn pattern(length: usize) -> Vec<u8> {
    (0..length as u32).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect()
}

/// What C# has as properties and this crate doesn't.
const ONLY_CSHARP: [&str; 7] =
    ["compression", "dataoffset", "dynamic", "size", "useboneweights", "usedbonecount", "bytes"];

fn normalize(key: &str) -> String {
    key.replace('_', "").to_lowercase()
}

/// Lists the differences between two JSON values. Names only differ in case and underscores.
fn compare(expected: &Value, actual: &Value, path: &str, differences: &mut Vec<String>) {
    match (expected, actual) {
        (Value::Object(expected), Value::Object(actual)) => {
            let find = |map: &serde_json::Map<String, Value>, name: &str| {
                map.iter().find(|(key, _)| normalize(key) == name).map_or(Value::Null, |(_, value)| value.clone())
            };
            for (key, value) in expected {
                let name = normalize(key);
                let is_known = actual.keys().any(|k| normalize(k) == name);
                if is_known || !(value.is_null() || ONLY_CSHARP.contains(&name.as_str())) {
                    compare(value, &find(actual, &name), &format!("{path}.{key}"), differences);
                }
            }
            for (key, value) in actual {
                if !value.is_null() && !expected.keys().any(|k| normalize(k) == normalize(key)) {
                    differences.push(format!("{path}.{key}: not in C#"));
                }
            }
        }
        (Value::Array(expected), Value::Array(actual)) if expected.len() == actual.len() => {
            for (i, (expected, actual)) in expected.iter().zip(actual).enumerate() {
                compare(expected, actual, &format!("{path}[{i}]"), differences);
            }
        }
        (Value::Number(a), Value::Number(b)) if a.is_f64() || b.is_f64() => {
            if a.as_f64().map(|v| v as f32) != b.as_f64().map(|v| v as f32) {
                differences.push(format!("{path}: {a} in C#, {b} here"));
            }
        }
        // The platforms' names are written differently
        (Value::String(a), Value::String(b)) if path.ends_with("Platform") && a.eq_ignore_ascii_case(b) => (),
        _ if expected != actual => differences.push(format!("{path}: {expected} in C#, {actual} here")),
        _ => (),
    }
}

fn assert_same<T: Serialize>(name: &str, expected: &Value, actual: T) {
    let mut differences = Vec::new();
    compare(expected, &serde_json::to_value(actual).unwrap(), "", &mut differences);
    assert!(
        differences.is_empty(),
        "{name}: {} differ: {:#?}",
        differences.len(),
        &differences[..differences.len().min(20)]
    );
}

fn assert_bytes(name: &str, expected: &[u8], actual: &[u8]) {
    if expected != actual {
        let first = expected.iter().zip(actual).position(|(a, b)| a != b);
        panic!("{name}: {} bytes in C#, {} here; first difference at {first:X?}", expected.len(), actual.len());
    }
}

/// Reads every file of a folder, compares its values and what is written with C#'s, and returns how many there were.
fn check_files<T: SoulsFile + Serialize>(folder: &str, extra: impl Fn(&T) -> Value) -> usize {
    let mut names: Vec<String> = std::fs::read_dir(path(folder))
        .unwrap()
        .filter_map(|entry| entry.unwrap().file_name().into_string().unwrap().strip_suffix(".json").map(String::from))
        .collect();
    names.sort();
    for name in &names {
        let name = format!("{folder}/{name}");
        let expected: Value = json(&format!("{name}.json"));
        let data = fixture(&format!("{name}.bin"));

        let file = T::from_bytes(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_same(&name, &expected["value"], &file);
        if let Some(expected) = expected.get("extra") {
            assert_same(&name, expected, extra(&file));
        }
        assert_eq!(T::is(&data), expected["matches"], "{name}");

        let written = file.to_bytes();
        if expected["canWrite"] == true {
            let out = path(&format!("{name}.written"));
            let expected = if out.exists() { std::fs::read(out).unwrap() } else { data };
            assert_bytes(&name, &expected, &written.unwrap_or_else(|e| panic!("{name}: {e}")));
        } else {
            assert!(written.is_err(), "{name} can't be written in C#");
        }
    }
    names.len()
}

fn no_extra<T>(_: &T) -> Value {
    Value::Null
}

// ---------------------------------------------------------------------------------------------------------- Vertices

#[derive(Deserialize)]
struct VertexCase {
    #[serde(rename = "Semantic")]
    semantic: LayoutSemantic,
    #[serde(rename = "Type")]
    r#type: LayoutType,
    #[serde(rename = "bigEndian")]
    big_endian: bool,
    #[serde(rename = "uvFactor")]
    uv_factor: f32,
    #[serde(rename = "Read")]
    read: String,
    #[serde(rename = "Rewrite")]
    rewrite: String,
    #[serde(rename = "Write")]
    write: String,
}

fn test_vertex(floats: &[f32], index: usize) -> Vertex {
    let mut position = index;
    let mut next = || {
        position += 31;
        floats[position % floats.len()]
    };
    let mut vertex = Vertex { position: Vector3::new(next(), next(), next()), ..Vertex::default() };
    vertex.bone_weights = std::array::from_fn(|_| next());
    vertex.bone_indices = std::array::from_fn(|_| next().to_bits() as i32);
    vertex.normal = Vector3::new(next(), next(), next());
    vertex.normal_w = next().to_bits() as i32;
    vertex.uvs = vec![Vector3::new(next(), next(), next()), Vector3::new(next(), next(), next())];
    vertex.tangents = vec![Vector4::new(next(), next(), next(), next())];
    vertex.bitangent = Vector4::new(next(), next(), next(), next());
    vertex.colors = vec![VertexColor { a: next(), r: next(), g: next(), b: next() }];
    vertex
}

fn dump(bw: &mut Writer, vertex: &Vertex) {
    bw.write_vector3(vertex.position);
    bw.write_f32s(&vertex.bone_weights);
    bw.write_i32s(&vertex.bone_indices);
    bw.write_vector3(vertex.normal);
    bw.write_i32(vertex.normal_w);
    bw.write_i32(vertex.uvs.len() as i32);
    vertex.uvs.iter().for_each(|&uv| bw.write_vector3(uv));
    bw.write_i32(vertex.tangents.len() as i32);
    vertex.tangents.iter().for_each(|&t| bw.write_vector4(t));
    bw.write_vector4(vertex.bitangent);
    bw.write_i32(vertex.colors.len() as i32);
    vertex.colors.iter().for_each(|c| bw.write_f32s(&[c.a, c.r, c.g, c.b]));
}

fn read_vertices(bytes: &[u8], floats: &[f32], case: &VertexCase, rewrite: bool) -> Result<Vec<u8>> {
    let layout = [LayoutMember::new(case.r#type, case.semantic, 0)];
    let mut data = bytes.to_vec();
    if matches!(case.r#type, LayoutType::Float1 | LayoutType::Float2 | LayoutType::Float3 | LayoutType::Float4) {
        let mut bw = Writer::new(case.big_endian);
        for (i, &value) in floats.iter().enumerate() {
            bw.write_f32(match (i % 4, case.semantic) {
                (3, LayoutSemantic::Position) => 0.0,
                (3, LayoutSemantic::Normal) => i as f32 - 4000.0,
                _ => value,
            });
        }
        data = bw.finish()?;
    }
    let mut br = Reader::new(case.big_endian, &data);
    let mut bw = Writer::new(rewrite && case.big_endian);
    for _ in 0..data.len() / layout[0].size() as usize {
        let mut vertex = Vertex::default();
        vertex.read(&mut br, &layout, case.uv_factor)?;
        if rewrite {
            vertex.write(&mut bw, &layout, case.uv_factor, &mut WriteQueue::default())?;
        } else {
            dump(&mut bw, &vertex);
        }
    }
    bw.finish()
}

fn write_vertices(vertices: &[Vertex], case: &VertexCase) -> Result<Vec<u8>> {
    let layout = [LayoutMember::new(case.r#type, case.semantic, 0)];
    let mut bw = Writer::new(case.big_endian);
    for vertex in vertices {
        vertex.write(&mut bw, &layout, case.uv_factor, &mut WriteQueue::default())?;
    }
    bw.finish()
}

#[test]
fn vertex_members_match() {
    let bytes = fixture("vertex/bytes.bin");
    let floats: Vec<f32> = fixture("vertex/floats.bin").as_chunks().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
    let vertices: Vec<Vertex> = (0..floats.len()).map(|i| test_vertex(&floats, i)).collect();
    let cases: Vec<VertexCase> = json("vertex/cases.json");
    let mut wrong = Vec::new();
    let mut supported = 0;
    for case in &cases {
        let mut check = |action: &str, expected: &str, actual: String| {
            supported += usize::from(expected != "error");
            if expected != actual {
                let name = format!("{action} {:?} {:?}, big-endian {}", case.r#type, case.semantic, case.big_endian);
                wrong.push(format!("{name}: {expected} in C#, {actual} here"));
            }
        };
        check("Read", &case.read, outcome(read_vertices(&bytes, &floats, case, false)));
        check("Rewrite", &case.rewrite, outcome(read_vertices(&bytes, &floats, case, true)));
        check("Write", &case.write, outcome(write_vertices(&vertices, case)));
    }
    assert!(wrong.is_empty(), "{} differ: {wrong:#?}", wrong.len());
    assert!(supported > 250, "{supported}");
}

// ------------------------------------------------------------------------------------------------------------ Models

#[test]
fn edge_indexes_match() {
    let data = fixture("edge_indexes.bin");
    let br = &mut Reader::new(true, &data);
    let mut blocks = 0;
    while br.position() < br.length() {
        let length = br.read_i32().unwrap() as usize;
        let count = br.read_i32().unwrap() as usize;
        let block = br.read_bytes(length).unwrap();
        let expected = br.read_u16s(count).unwrap();
        assert_eq!(decompress_indexes(&mut Reader::new(true, block), count).unwrap(), expected, "{count} indexes");
        blocks += 1;
    }
    assert_eq!(blocks, 85);
}

#[test]
fn flver2_matches() {
    let count = check_files::<Flver2>("flver2", |model| {
        let meshes = model.meshes.iter().map(|mesh| {
            let triangles: Vec<_> = mesh
                .face_sets
                .iter()
                .flat_map(|f| [false, true].map(|all| [f.triangulate(true, all), f.triangulate(false, all)]))
                .collect();
            let has_faces = !mesh.face_sets.is_empty() && !mesh.vertices.is_empty();
            serde_json::json!({ "faces": has_faces.then(|| mesh.faces(0)), "triangles": triangles })
        });
        meshes.collect()
    });
    assert_eq!(count, 57);
}

#[test]
fn flver0_matches() {
    let count = check_files::<Flver0>("flver0", |model| {
        let version = model.header.version;
        let meshes = model.meshes.iter().map(|mesh| {
            let triangles = [(false, false), (true, false), (false, true)]
                .map(|(all, flip)| mesh.triangulate(version, all, flip).unwrap());
            serde_json::json!({
                "triangles": triangles,
                "face_counts": [mesh.face_count(version, false), mesh.face_count(version, true)]
            })
        });
        meshes.collect()
    });
    assert_eq!(count, 24);
}

#[test]
fn transforms_match() {
    let expected: Value = json("transforms.json");
    let nodes: Vec<Node> = expected["Nodes"].as_array().unwrap().iter().map(node).collect();
    for (i, node) in nodes.iter().enumerate() {
        assert_matrix(&expected["Local"][i], node.compute_local_transform());
        assert_matrix(&expected["World"][i], compute_bone_world_matrix(&nodes, i).unwrap());
    }
    assert_eq!(nodes.len(), 4);
}

fn node(value: &Value) -> Node {
    let vector = |name: &str| {
        let get = |axis: &str| value[name][axis].as_f64().unwrap() as f32;
        Vector3::new(get("X"), get("Y"), get("Z"))
    };
    Node {
        parent_index: value["ParentIndex"].as_i64().unwrap() as i16,
        translation: vector("Translation"),
        rotation: vector("Rotation"),
        scale: vector("Scale"),
        ..Node::default()
    }
}

/// Bit for bit on Linux, where the fixtures were made. Elsewhere the C runtime's sines may differ in the last bit.
fn assert_matrix(expected: &Value, actual: Matrix4x4) {
    let expected: Vec<f32> = expected.as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as f32).collect();
    let actual: Vec<f32> = actual.rows().into_iter().flat_map(|row| [row.x, row.y, row.z, row.w]).collect();
    let is_same =
        |(a, b): (&f32, &f32)| a.to_bits() == b.to_bits() || !cfg!(target_os = "linux") && (a - b).abs() < 1e-5;
    assert_eq!(expected.len(), actual.len());
    assert!(expected.iter().zip(&actual).all(is_same), "{expected:?} in C#, {actual:?} here");
}

// ---------------------------------------------------------------------------------------------------------- Textures

#[test]
fn tpf_matches() {
    let count = check_files::<Tpf>("tpf", |tpf| {
        let describe = |t: &Texture| Value::from(format!("{} {}", t.bytes.len(), hash(&t.bytes)));
        tpf.textures.iter().map(describe).collect()
    });
    assert_eq!(count, 39);
}

fn dds_file(four_cc: &str, format: u32, size: (i32, i32), mips: i32, depth: i32, caps2: u32, length: usize) -> Vec<u8> {
    let mut dds = Dds {
        dw_width: size.0,
        dw_height: size.1,
        dw_mip_map_count: mips,
        dw_depth: depth,
        dw_caps2: caps2,
        ..Dds::default()
    };
    dds.ddspf.dw_four_cc = four_cc.into();
    if four_cc == "DX10" {
        dds.header10 = Some(HeaderDxt10 {
            dxgi_format: DxgiFormat(format),
            misc_flag: if dds.is_cubemap() { HeaderDxt10::TEXTURECUBE } else { 0 },
            ..HeaderDxt10::default()
        });
    }
    dds.write(&pattern(length)).unwrap()
}

#[test]
fn edited_texture_matches() {
    let mut tpf = Tpf::from_bytes(&fixture("tpf/cubemap.bin")).unwrap();
    tpf.textures[0].bytes = dds_file("DXT5", 0, (32, 16), 0, 2, Dds::DDSCAPS2_VOLUME, 1024).into();
    assert_bytes("edited", &fixture("tpf/edited.bin"), &tpf.to_bytes().unwrap());
}

#[test]
fn dds_matches() {
    let expected: Value = json("dds.json");
    let headers = expected["Headers"].as_array().unwrap();
    for header in headers {
        let hex = header["Data"].as_str().unwrap();
        let data: Vec<u8> =
            (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap()).collect();
        let dds = Dds::from_bytes(&data).unwrap();
        assert_same("dds", &header["Value"], &dds);
        assert_eq!(dds.dxgi_format().0, header["Format"], "{:?}", dds.ddspf.dw_four_cc);
        assert_eq!(dds.data_offset(), header["DataOffset"]);
        assert_eq!(header["Rewritten"], true);
        assert_bytes("dds", &data, &dds.write(&data[dds.data_offset()..]).unwrap());
    }
    assert_eq!(headers.len(), 30);

    let numbers = 0..300u32;
    let names: Vec<_> = numbers.clone().filter_map(|i| DxgiFormat(i).name()).collect();
    assert_eq!(serde_json::json!(names), expected["Names"]);

    let known: Vec<u32> = numbers
        .filter(|&i| {
            let file = dds_file("DX10", i, (4, 4), 1, 0, 0, 0);
            Dds::from_bytes(&file).is_ok()
        })
        .collect();
    assert_eq!(serde_json::json!(known), expected["Known"]);

    for format in 0..=255u8 {
        let expected = expected["TextureFormats"].get(format.to_string()).and_then(Value::as_u64);
        assert_eq!(texture_format(format).map(|f| u64::from(f.0)), expected, "{format}");
    }

    for (i, size) in expected["Sizes"].as_array().unwrap().iter().enumerate() {
        let format = DxgiFormat(i as u32);
        let block = if format.is_block_compressed() { 4 } else { 1 };
        let bits = format.bits_per_pixel();
        assert_eq!(serde_json::json!([bits * block * block / 8, block, bits]), *size, "format {i}");
    }
}

fn numbers<const N: usize>(line: &str) -> [usize; N] {
    let values: Vec<usize> = line.split(' ').map(|v| v.parse().unwrap()).collect();
    values.try_into().unwrap()
}

#[test]
fn headerized_textures_match() {
    let text = String::from_utf8(fixture("headerize.txt")).unwrap();
    let data = pattern(0x40000);
    let mut wrong = Vec::new();
    let mut succeeded = 0;
    for line in text.lines() {
        let split = line.match_indices(' ').nth(7).unwrap().0;
        let (input, expected) = (&line[..split], &line[split + 1..]);
        let [platform, format, r#type, width, height, mips, count, length] = numbers(input);
        let texture = Texture {
            platform: (platform as u8).try_into().unwrap(),
            format: format as u8,
            r#type: (r#type as u8).try_into().unwrap(),
            mipmaps: mips as u8,
            bytes: data[..length].into(),
            header: Some(TexHeader {
                width: width as i16,
                height: height as i16,
                texture_count: count as i32,
                dxgi_format: texture_format(format as u8).unwrap().0 as i32,
                ..TexHeader::default()
            }),
            ..Texture::default()
        };
        let actual = outcome(texture.headerize().map(|bytes| bytes.to_vec()));
        succeeded += usize::from(expected != "error");
        if actual != expected {
            wrong.push(format!("{input}: {expected} in C#, {actual} here"));
        }
    }
    assert!(wrong.is_empty(), "{} differ: {:#?}", wrong.len(), &wrong[..wrong.len().min(20)]);
    assert!(succeeded > 1500, "{succeeded}");
}

#[test]
fn textures_from_dds_match() {
    let formats = [
        ("DXT1", 0),
        ("DXT5", 0),
        ("ATI2", 0),
        ("q\0\0\0", 0),
        ("\0\0\0\0", 0),
        ("DX10", 98),
        ("DX10", 87),
        ("DX10", 65),
        ("DX10", 86),
        ("DX10", 0),
        ("DX10", 66),
    ];
    let text = String::from_utf8(fixture("from_dds.txt")).unwrap();
    let mut wrong = Vec::new();
    let mut succeeded = 0;
    for line in text.lines() {
        let (input, expected) = line.split_once(" | ").unwrap();
        let (input, file_hash) = input.rsplit_once(' ').unwrap();
        let [platform, format, width, height, mips, depth, caps2, length] = numbers(input);
        let (four_cc, format) = formats[format];
        let size = (width as i32, height as i32);
        let file = dds_file(four_cc, format, size, mips as i32, depth as i32, caps2 as u32, length);
        assert_eq!(hash(&file), file_hash, "{input}");

        let platform = Platform::try_from(platform as u8).unwrap();
        let actual = Texture::from_dds("name", 5, 0, Arc::from(file), platform).map_or("error".into(), |texture| {
            let header = texture.header.map_or("     ".into(), |h| {
                format!("{} {} {} {} {}", h.width, h.height, h.texture_count, h.unk2, h.dxgi_format)
            });
            let header = if header.trim().is_empty() { "    ".to_string() } else { header };
            let (length, hash) = (texture.bytes.len(), hash(&texture.bytes));
            format!("{} {} {header} {length} {hash}", texture.r#type as u8, texture.mipmaps)
        });
        succeeded += usize::from(expected != "error");
        if actual != expected {
            wrong.push(format!("{input}: {expected} in C#, {actual} here"));
        }
    }
    assert!(wrong.is_empty(), "{} differ: {:#?}", wrong.len(), &wrong[..wrong.len().min(20)]);
    assert!(succeeded > 1000, "{succeeded}");
}

#[test]
fn damaged_textures_fail() {
    // Counts of images that would all be empty, and far more than fit in memory
    let damaged = dds_file("DXT1", 0, (0, 0), i32::MAX, 0, Dds::DDSCAPS2_VOLUME, 32);
    assert!(Texture::from_dds("name", 0, 0, damaged.into(), Platform::Ps4).is_err());
    let header = TexHeader { width: 8, height: 8, texture_count: i32::MAX, dxgi_format: 71, ..TexHeader::default() };
    for bytes in [vec![], vec![1; 3], vec![1; 0x1000]] {
        for platform in [Platform::Pc, Platform::Ps3, Platform::Ps4] {
            let header = Some(header.clone());
            let texture = Texture { platform, bytes: bytes.clone().into(), header, ..Texture::default() };
            assert!(texture.headerize().is_err());
        }
    }
}

#[test]
fn unsupported_platforms_fail() {
    let dds: Arc<[u8]> = dds_file("DXT1", 0, (8, 8), 1, 0, 0, 32).into();
    for platform in [Platform::Xbox360, Platform::Xbone, Platform::Ps5, Platform::NintendoSwitch2] {
        assert!(Texture::from_dds("name", 0, 0, dds.clone(), platform).is_err());
        let header = TexHeader { width: 8, height: 8, dxgi_format: 71, ..TexHeader::default() };
        let bytes = vec![1; 0x1000].into();
        let texture = Texture { platform, r#type: TexType::Texture, bytes, header: Some(header), ..Texture::default() };
        // The others can be read, only not made
        assert_eq!(texture.headerize().is_err(), platform == Platform::Xbone);
    }
}

// -------------------------------------------------------------------------------------- Materials, lights and lists

#[test]
fn mtd_matches() {
    assert_eq!(check_files::<Mtd>("mtd", no_extra), 4);
}

#[test]
fn matbin_matches() {
    assert_eq!(check_files::<Matbin>("matbin", no_extra), 3);
}

#[test]
fn btl_matches() {
    assert_eq!(check_files::<Btl>("btl", no_extra), 34);
}

#[test]
fn default_light_matches() {
    let light =
        Light { unique_id_time: 0, unique_id_part1: 0, unique_id_part2: 0, unique_id_part3: 0, ..Light::default() };
    let btl = Btl { lights: vec![light], ..Btl::default() };
    assert_bytes("btl/default", &fixture("btl/default.bin"), &btl.to_bytes().unwrap());
}

#[test]
fn btab_matches() {
    assert_eq!(check_files::<Btab>("btab", no_extra), 8);
}

#[test]
fn enfl_matches() {
    assert_eq!(check_files::<Enfl>("enfl", no_extra), 7);
}

#[test]
fn enfl_hash_table_matches() {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Unsorted {
        hashes: Vec<i64>,
        strings: Vec<String>,
    }
    let Unsorted { hashes, strings } = json("enfl_unsorted.json");
    let struct2s = hashes.into_iter().map(|unk1| EnflEntry { unk1 }).collect();
    let mut enfl = Enfl { struct1s: Vec::new(), struct2s, strings };
    let expected = Enfl::from_bytes(&fixture("enfl_unsorted.bin")).unwrap();
    // C# has the table from before, which keeps its size
    enfl.struct1s = expected.struct1s.clone();
    assert_bytes("enfl_unsorted", &fixture("enfl_unsorted.bin"), &enfl.to_bytes().unwrap());

    for [entries, buckets] in json::<Vec<[usize; 2]>>("enfl_buckets.json") {
        assert_eq!(Enfl::bucket_count(entries), buckets, "{entries} entries");
    }

    enfl.strings.pop();
    assert!(enfl.to_bytes().is_err());
}
