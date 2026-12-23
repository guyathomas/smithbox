//! Compares MOPP code and rebuilt hkp meshes with what the C# library makes (tauri/parity, HavokMoppBuild.cs). The
//! input is made here with the same random numbers as there, so the fixtures only have results.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use sb_havok::{profile, HavokDocument, HavokProfile, ObjectId, Record};
use sb_hkgeom::builders::hkp::{self, BuiltMesh, Mesh};
use sb_hkgeom::builders::mopp::{self, Triangle};
use sb_hkgeom::collision::submeshes;
use sb_io::{Error, Result, Vector3, Vector4};

fn path(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "mopp_build", name].iter().collect()
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// splitmix64
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, limit: i32) -> i32 {
        (self.next() % limit as u64) as i32
    }

    fn real(&mut self, range: f32) -> f32 {
        ((self.next() >> 40) as i32 - (1 << 23)) as f32 / (1 << 23) as f32 * range
    }

    fn point(&mut self, range: f32) -> Vector3 {
        let [x, y, z] = [0; 3].map(|_| self.real(range));
        Vector3::new(x, y, z)
    }
}

/// FNV-1a, 64 bits.
struct Hash(u64);

impl Hash {
    fn new() -> Self {
        Self(0xCBF2_9CE4_8422_2325)
    }

    fn add(&mut self, data: &[u8]) {
        for &byte in data {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x100_0000_01B3);
        }
    }

    fn int(&mut self, value: u32) {
        self.add(&value.to_le_bytes());
    }

    fn of(data: &[u8]) -> Self {
        let mut hash = Self::new();
        hash.add(data);
        hash
    }
}

impl std::fmt::Display for Hash {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:016X}", self.0)
    }
}

const KINDS: [&str; 11] =
    ["soup", "terrain", "wide", "same", "storages", "keys", "flat", "points", "huge", "line", "broken"];

fn triangles(kind: &str, count: i32) -> Vec<Triangle> {
    let mut random = Rng((count * 31 + KINDS.iter().position(|k| *k == kind).unwrap() as i32) as u64);
    let mut result: Vec<Triangle> = Vec::new();
    for i in 0..count {
        let center = random.point(50.0);
        let [mut a, mut b, mut c] = [0; 3].map(|_| center + random.point(2.0));
        let mut key = i as u32;
        match kind {
            "terrain" => {
                let (x, z) = ((i % 40) as f32, (i / 40) as f32);
                a = Vector3::new(x, a.y / 8.0, z);
                b = Vector3::new(x + 1.0, b.y / 8.0, z);
                c = Vector3::new(x, c.y / 8.0, z + 1.0);
            }
            "wide" => [a, b, c] = [a, b, c].map(|v| v * 100.0),
            "same" => {
                [a, b, c] = [Vector3::new(1.0, 2.0, 3.0), Vector3::new(2.0, 2.0, 3.0), Vector3::new(1.0, 2.0, 4.0)];
                key = (count - i) as u32;
            }
            "storages" => key |= (random.below(7) as u32) << 20,
            "keys" => key = if i % 5 == 4 { result[i as usize - 3].key } else { random.next() as u32 },
            "flat" => [a.y, b.y, c.y] = [1e-3; 3],
            "points" => {
                [a, b, c] = [Vector3::new((i % 3) as f32, (i % 2) as f32, 0.0); 3];
                key = random.below(1000) as u32;
            }
            "huge" => [a, b, c] = [a, b, c].map(|v| v * 1e30),
            "line" => {
                [a, b, c] = [Vector3::new(0.0, 0.0, i as f32 * 0.37); 3];
                key *= 300;
            }
            "broken" if i % 4 == 1 => {
                a.x = if i % 8 == 1 { f32::INFINITY } else { f32::NAN };
                c.y = f32::NEG_INFINITY;
            }
            _ => {}
        }
        result.push(Triangle { vertices: [a, b, c], key });
    }
    result
}

fn boxes(triangles: &[Triangle]) -> Vec<(Vector3, Vector3)> {
    let mut random = Rng(triangles.len() as u64);
    let all = |v| Vector3::splat(v);
    let mut boxes = vec![(all(-1e9), all(1e9)), (all(1.0), all(0.0)), (all(f32::NAN), all(f32::NAN))];
    for i in 0..30 {
        let center = match triangles {
            [] => random.point(2.0),
            _ => triangles[random.below(triangles.len() as i32) as usize].vertices[0],
        };
        let size = all(random.real(if i % 3 == 0 { 0.01 } else { 5.0 }).abs());
        boxes.push((center - size, center + size));
    }
    boxes
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

#[test]
fn code_matches() {
    let cases: Vec<String> = serde_json::from_slice(&fixture("codes.json")).unwrap();
    assert_eq!(cases.len(), 93);
    for expected in cases {
        let mut words = expected.split(' ');
        let (kind, count) = (words.next().unwrap(), words.next().unwrap().parse().unwrap());
        let triangles = triangles(kind, count);
        let mopp = mopp::compile(&triangles);

        let (mut found, mut total) = (Hash::new(), 0);
        for (min, max) in boxes(&triangles) {
            let keys = mopp::query(&mopp.code, mopp.offset, min, max).ok();
            // Not from C#, but what the code is for
            if let (Some(keys), true) = (&keys, kind != "broken") {
                let keys: HashSet<u32> = keys.iter().copied().collect();
                for Triangle { vertices: [a, b, c], key } in &triangles {
                    let (lo, hi) = (a.min(b.min(*c)).max(min), a.max(b.max(*c)).min(max));
                    let is_reached = lo.x <= hi.x && lo.y <= hi.y && lo.z <= hi.z;
                    assert!(
                        !is_reached || keys.contains(key),
                        "{kind} {count}: {key} isn't found from {min:?} to {max:?}"
                    );
                }
            }
            found.int(keys.as_ref().map_or(u32::MAX, |keys| keys.len() as u32));
            for key in keys.unwrap_or_default() {
                found.int(key);
                total += 1;
            }
        }
        let all = mopp::all_terminals(&mopp.code).map(|keys| {
            let mut hash = Hash::new();
            keys.iter().for_each(|&key| hash.int(key));

            let mut given: Vec<u32> = triangles.iter().map(|t| t.key).collect();
            let mut keys = keys;
            given.sort_unstable();
            keys.sort_unstable();
            assert_eq!(keys, given, "{kind} {count}: every triangle is in the code once");
            hash.to_string()
        });
        let v = mopp.offset;
        let bits = |v: f32| if v.is_nan() { "NaN".to_owned() } else { format!("{:08X}", v.to_bits()) };
        let actual = [
            kind,
            &count.to_string(),
            &[v.x, v.y, v.z, v.w].map(bits).join(","),
            &mopp.code.len().to_string(),
            &Hash::of(&mopp.code).to_string(),
            &total.to_string(),
            &found.to_string(),
            &all.unwrap_or("error".to_owned()),
            &if mopp.code.len() <= 48 { hex(&mopp.code) } else { "-".to_owned() },
        ];
        assert_eq!(actual.join(" "), expected);
    }
}

/// Makes the code that Program makes in C#.
struct Program {
    random: Rng,
    code: Vec<u8>,
}

impl Program {
    fn code(index: i32) -> Vec<u8> {
        let mut program = Self { random: Rng(index as u64), code: Vec::new() };
        if index % 3 != 0 {
            program.node(1 + index % 4);
            return program.code;
        }
        while program.code.len() < 60 {
            match program.random.below(4) {
                0 => {
                    let skipped = program.random.below(9);
                    program.jump(skipped);
                }
                1 => {
                    let at = program.split();
                    program.code[at] = program.random.below(20) as u8;
                }
                _ => program.instruction(),
            }
        }
        program.code
    }

    /// An opcode, and the number of the random ones after it.
    fn opcode(&mut self, first: i32, kinds: i32) {
        let kind = self.random.below(kinds);
        self.code.push((first + kind) as u8);
    }

    fn fill(&mut self, count: i32) {
        for _ in 0..count {
            let limit = if self.random.below(3) == 0 { 256 } else { 12 };
            let byte = self.random.below(limit) as u8;
            self.code.push(byte);
        }
    }

    fn jump(&mut self, skipped: i32) {
        let size = self.random.below(5) as usize;
        self.code.push(if size == 4 { 0x70 } else { 5 + size as u8 });
        self.code.resize(self.code.len() + size.min(3), 0);
        let target = if size == 4 { self.code.len() + 1 } else { 0 };
        self.code.push((target + skipped as usize) as u8);
    }

    fn instruction(&mut self) {
        match self.random.below(5) {
            0 => {
                self.opcode(1, 4);
                self.fill(3);
            }
            1 => {
                let size = self.random.below(3);
                self.code.push(9 + size as u8);
                self.fill(1 << size);
            }
            2 => {
                self.opcode(0x26, 3);
                let byte = self.random.below(4) as u8;
                self.code.push(byte);
                self.fill(1);
            }
            3 => {
                self.opcode(0x4F, 4);
                self.fill(3);
            }
            _ => self.opcode(0x30, 32),
        }
    }

    /// Gives the place of the jump to the right side, which follows.
    fn split(&mut self) -> usize {
        let kind = self.random.below(3);
        match kind {
            0 => self.opcode(0x10, 13),
            1 => self.opcode(0x20, 3),
            _ => self.opcode(0x23, 3),
        }
        self.fill(if kind == 1 { 1 } else { 2 });
        self.code.resize(self.code.len() + if kind == 2 { 4 } else { 1 }, 0);
        self.code.len() - 1
    }

    fn node(&mut self, depth: i32) {
        for _ in 0..self.random.below(3) {
            if self.random.below(4) > 0 {
                self.instruction();
                continue;
            }
            let skipped = self.random.below(6);
            self.jump(skipped);
            self.fill(skipped);
        }
        if depth == 0 || self.random.below(5) == 0 {
            self.opcode(0x30, 35);
            self.fill(3);
            return;
        }
        let jump = self.split();
        self.node(depth - 1);
        self.code[jump] = (self.code.len() - jump - 1) as u8;
        self.node(depth - 1);
    }
}

#[test]
fn queries_of_other_code_match() {
    let expected: Vec<String> = serde_json::from_slice(&fixture("programs.json")).unwrap();
    let nested = |depth: usize| [[0x20, 0, 1, 0x31].repeat(depth), vec![0x30]].concat();
    let mut programs: Vec<Vec<u8>> = (0..300).map(Program::code).collect();
    programs.extend([Vec::new(), nested(4096), nested(4097)]);
    assert_eq!(programs.len(), expected.len());

    let offset = Vector4::new(-1.0, 0.0, 1.0, 65536.0);
    let (low, high, point) = (Vector3::new(-1.0, 0.0, 1.0), Vector3::new(3.0, 2.0, 5.0), Vector3::new(4.0, 9.0, 3.0));
    for (i, (code, expected)) in programs.iter().zip(expected).enumerate() {
        let mut hash = Hash::new();
        let results =
            [mopp::all_terminals(code), mopp::query(code, offset, low, high), mopp::query(code, offset, point, point)];
        let mut actual = String::new();
        for keys in results {
            match keys {
                Ok(keys) => {
                    actual += &format!("{} ", keys.len());
                    keys.iter().for_each(|&key| hash.int(key));
                }
                Err(_) => actual += "error ",
            }
        }
        assert_eq!(format!("{actual}{hash}"), expected, "program {i}: {}", hex(code));
    }
}

/// The NaN that .NET calculates, and files hold, has its sign bit set. The offset gets the same.
#[test]
fn nan_keeps_its_bits() {
    let nan = f32::from_bits(0xFFC0_0000);
    let vertices = [Vector3::ZERO, Vector3::UNIT_X, Vector3::new(1.0, nan, 1.0)];
    let Vector4 { x, y, z, w } = mopp::compile(&[Triangle { vertices, key: 0 }]).offset;
    assert_eq!([x, y, z, w].map(f32::to_bits), [0xFFC0_0000; 4]);
}

/// C# never ends with these.
#[test]
fn endless_code_is_an_error() {
    let itself = [0x70, 0, 0, 0, 0];
    let back = [0x31, 0x08, 0xFF, 0xFF, 0xFF, 0xFA];
    // Both sides of every split are the next one
    let doubling = [[0x20, 0, 0].repeat(60), vec![0x30]].concat();
    for code in [&itself[..], &back[1..], &doubling] {
        assert!(mopp::all_terminals(code).is_err());
    }
    assert_eq!(mopp::all_terminals(&back).unwrap(), [1]);
}

#[test]
fn damaged_code_is_survived() {
    let code = mopp::compile(&triangles("storages", 100)).code;
    let mut random = Rng(3);
    for _ in 0..3000 {
        let mut damaged = code.clone();
        for _ in 0..1 + random.below(8) {
            let at = random.below(code.len() as i32) as usize;
            damaged[at] = random.next() as u8;
        }
        damaged.truncate(random.below(2 * code.len() as i32) as usize);
        let _ = mopp::all_terminals(&damaged);
        let _ = mopp::query(&damaged, Vector4::new(-50.0, -50.0, -50.0, 1e5), Vector3::ZERO, Vector3::splat(9.0));
    }
}

const FILES: [(&str, &HavokProfile); 5] = [
    ("des", &profile::DES),
    ("ds1", &profile::DS1),
    ("ds2", &profile::DS2),
    ("ds2s", &profile::DS2S),
    ("ds1r", &profile::DS1R),
];

/// What C# reads from the shapes of a file, and what it writes after each edit.
fn expected(name: &str) -> (Vec<String>, BTreeMap<String, String>) {
    let mut json: serde_json::Value = serde_json::from_slice(&fixture(&format!("{name}.json"))).unwrap();
    let [meshes, edits] = ["Meshes", "Edits"].map(|part| json[part].take());
    (serde_json::from_value(meshes).unwrap(), serde_json::from_value(edits).unwrap())
}

fn trees(document: &HavokDocument) -> Vec<ObjectId> {
    document.objects.objects_of("hkpMoppBvTreeShape").map(|(id, _)| id).collect()
}

fn describe(mesh: &Mesh) -> String {
    let mut hash = Hash::new();
    for storage in &mesh.storages {
        storage.vertices.iter().for_each(|v| [v.x, v.y, v.z].iter().for_each(|v| hash.int(v.to_bits())));
        storage.triangles.iter().flatten().for_each(|&i| hash.int(i as u32));
    }
    let list = |value: &dyn Fn(&hkp::Storage) -> u32| {
        mesh.storages.iter().map(|s| value(s).to_string()).collect::<Vec<_>>().join(" ")
    };
    let vertices = list(&|s| s.vertices.len() as u32);
    let triangles = list(&|s| s.triangles.len() as u32);
    format!(
        "shift {}, vertices {vertices}, triangles {triangles}, materials {}, {hash}",
        mesh.key_shift,
        list(&|s| s.material)
    )
}

#[test]
fn meshes_match() {
    for (name, game) in FILES {
        let document = HavokDocument::read(&fixture(&format!("{name}.hkx")), game, None).unwrap();
        let actual: Vec<String> = trees(&document)
            .into_iter()
            .map(|tree| match hkp::read(&document.objects, tree) {
                Ok(Some(mesh)) => {
                    assert!(hkp::is_supported(&document.objects, tree));
                    for (s, storage) in mesh.storages.iter().enumerate() {
                        (0..storage.triangles.len()).for_each(|t| assert_eq!(mesh.from_key(mesh.key(s, t)), (s, t)));
                    }
                    describe(&mesh)
                }
                Ok(None) => {
                    assert!(!hkp::is_supported(&document.objects, tree));
                    "unsupported".to_owned()
                }
                Err(_) => "error".to_owned(),
            })
            .collect();
        assert_eq!(actual, expected(name).0, "{name}");
    }
}

type NewMesh = (Vec<Vector3>, Vec<[i32; 3]>, Vec<u32>);

/// The input of a new mesh.
fn input(kind: &str) -> NewMesh {
    fn soup(count: i32, triangles: i32, material: impl Fn(usize) -> u32) -> NewMesh {
        let mut random = Rng(99);
        let vertices = (0..count).map(|_| random.point(30.0)).collect();
        let indices = (0..triangles).map(|_| [0; 3].map(|_| random.below(count))).collect();
        (vertices, indices, (0..triangles as usize).map(material).collect())
    }
    match kind {
        "small" => soup(9, 40, |i| [1, 20, 7, 0, 70001][i % 5]),
        "few materials" => {
            let (vertices, triangles, _) = soup(30, 12, |_| 0);
            (vertices, triangles, vec![301, 20])
        }
        "no materials" => {
            let (vertices, triangles, _) = soup(30, 12, |_| 0);
            (vertices, triangles, Vec::new())
        }
        "many materials" => soup(200, 300, |i| i as u32 % 60),
        "too many materials" => soup(200, 5000, |i| i as u32),
        "empty" => Default::default(),
        "no area" => {
            let vertices = vec![Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_X * 2.0];
            (vertices, vec![[0, 1, 2], [1, 1, 0]], vec![1, 1])
        }
        "small area" => {
            let sizes = (0..8).map(|i| 0.0009 + i as f32 * 0.00003);
            let vertices = sizes.flat_map(|size| [Vector3::ZERO, Vector3::UNIT_X * size, Vector3::UNIT_Z * size]);
            (vertices.collect(), (0..8).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect(), Vec::new())
        }
        "missing vertex" | "negative vertex" => {
            let (vertices, mut triangles, materials) = soup(5, 3, |_| 1);
            triangles.push([0, 1, if kind == "missing vertex" { 5 } else { -1 }]);
            (vertices, triangles, materials)
        }
        "large" => {
            let mut random = Rng(99);
            let vertices = (0..270 * 270).map(|i| Vector3::new((i % 270) as f32, random.real(1.0), (i / 270) as f32));
            let vertices = vertices.collect();
            let corners = (0..269 * 269).map(|i| i / 269 * 270 + i % 269);
            let triangles = corners.map(|corner| [corner, corner + 1, corner + 270]).collect();
            (vertices, triangles, (0..269 * 269).map(|i| if i % 1000 == 0 { 2 } else { 1 }).collect())
        }
        _ => panic!("{kind}?"),
    }
}

/// Makes the shape an edit makes in C#, or gives what it says there instead.
fn edit(document: &mut HavokDocument, kind: &str, tree: ObjectId) -> Result<Option<BuiltMesh>> {
    let graph = &mut document.objects;
    let moved = |mesh: Option<Mesh>| -> Vec<Vec<Vector3>> {
        let storages = mesh.map(|mesh| mesh.storages).unwrap_or_default().into_iter();
        let place = |v: Vector3| v * 0.75 + Vector3::new(1.0, -2.0, 3.5);
        storages.map(|storage| storage.vertices.into_iter().map(place).collect()).collect()
    };
    let mut skip = HashSet::new();
    let vertices = match kind {
        "moved" | "flat" | "skipped" | "fewer storages" | "fewer vertices" => {
            let mut vertices = moved(hkp::read(graph, tree)?);
            match kind {
                "flat" => {
                    vertices.iter_mut().flatten().for_each(|v| v.y = -0.0);
                    skip.extend([0, 2, 1 << 20, 3 << 20]);
                }
                "skipped" => skip.extend((0..40).map(|i| ((i / 10) << 20) | (i % 10))),
                "fewer storages" if !vertices.is_empty() => drop(vertices.remove(0)),
                "fewer vertices" => vertices.iter_mut().take(1).for_each(|v| drop(v.drain(..v.len().min(1)))),
                _ => {}
            }
            vertices
        }
        _ => {
            let (vertices, triangles, materials) = input(kind);
            return hkp::build_new(graph, tree, &vertices, &triangles, &materials);
        }
    };
    let shape = hkp::rebuild(graph, tree, &vertices, &skip)?;
    Ok(shape.map(|shape| BuiltMesh { shape, keys: Vec::new() }))
}

#[test]
fn rebuilt_files_match() {
    for (name, game) in FILES {
        let host = fixture(&format!("{name}.hkx"));
        let (_, edits) = expected(name);
        let read = HavokDocument::read(&host, game, None).unwrap();
        for (edit_name, expected_result) in &edits {
            let context = format!("{name}: {edit_name}");
            let (kind, tree) = edit_name.split_once(", ").unwrap();
            // Written beside the edit they are of
            if kind.starts_with("keys of ") || kind.starts_with("materials of ") {
                continue;
            }
            let tree: usize = tree.parse().unwrap();
            let mut document = read.clone();
            let from = trees(&document)[tree];
            let result = if kind == "other file" {
                let copied = hkp::copy_object(&read.objects, from, &mut document.objects);
                copied.and_then(|copied| edit(&mut document, "small", copied))
            } else if let Some((bits, kind)) = kind.split_once(" bits ") {
                let tree = document.objects[from].record("child").unwrap();
                let mesh = tree.pointer("childShape").unwrap().unwrap();
                document.objects[mesh].set("numBitsForSubpartIndex", bits.parse::<i32>().unwrap()).unwrap();
                edit(&mut document, kind, from)
            } else {
                edit(&mut document, kind, from)
            };
            let built = match result {
                Ok(Some(built)) => built,
                Ok(None) => {
                    assert_eq!("none", expected_result, "{context}");
                    continue;
                }
                Err(error) => {
                    assert_eq!("error", expected_result, "{context}: {error}");
                    continue;
                }
            };

            if let Some(expected) = edits.get(&format!("keys of {kind}, {tree}")) {
                let mut hash = Hash::new();
                built.keys.iter().for_each(|key| hash.int(key.unwrap_or(u32::MAX)));
                assert_eq!(&format!("{} {hash}", built.keys.iter().flatten().count()), expected, "{context}");
            }
            if let Some(expected) = edits.get(&format!("materials of {kind}, {tree}")) {
                assert_eq!(&materials(&document, built.shape).unwrap(), expected, "{context}");
            }

            let graph = &mut document.objects;
            let body = graph.objects_of("hkpRigidBody").next().unwrap().0;
            assert_eq!(hkp::body_name(graph, body), Some("h0001B1"), "{context}");
            assert!(hkp::set_body_name(graph, body, "h9999B1").unwrap());
            assert!(hkp::set_body_shape(graph, body, built.shape).unwrap());
            let root = document.root;
            graph[root].list_mut::<Record>("namedVariants").unwrap().truncate(1);
            let data = document.write().unwrap_or_else(|e| panic!("{context}: {e}"));

            let file = format!("{name}_{kind}{tree}.hkx");
            if path(&file).exists() {
                let expected = fixture(&file);
                let first = data.iter().zip(&expected).position(|(a, b)| a != b);
                assert_eq!((first, data.len()), (None, expected.len()), "{context}: first different byte, and length");
            }
            assert_eq!(&format!("{} {}", data.len(), Hash::of(&data)), expected_result, "{context}");
        }
    }
}

/// The materials of the first storages of a plain mesh.
fn materials(document: &HavokDocument, shape: ObjectId) -> Result<String> {
    let graph = &document.objects;
    let missing = || Error::invalid_operation("missing");
    let mesh = graph[shape].record("child")?.pointer("childShape")?.ok_or_else(missing)?;
    let storages = graph[mesh].list::<sb_havok::Value>("meshstorage")?.iter().take(5).map(|storage| {
        let sb_havok::Value::Pointer(Some(id)) = storage else { return Err(missing()) };
        let material: u32 = graph[*id].list::<Record>("materials")?.first().ok_or_else(missing)?.int("filterInfo")?;
        Ok(format!("{material}x{}", graph[*id].list::<u8>("materialIndices")?.len()))
    });
    Ok(storages.collect::<Result<Vec<_>>>()?.join(" "))
}

#[test]
fn only_bodies_take_shapes() {
    let mut document = HavokDocument::read(&fixture("ds1.hkx"), &profile::DS1, None).unwrap();
    let (root, tree) = (document.root, trees(&document)[0]);
    let graph = &mut document.objects;
    let body = graph.objects_of("hkpRigidBody").next().unwrap().0;
    let gone = ObjectId(u32::MAX);
    assert!(!hkp::set_body_shape(graph, tree, tree).unwrap());
    assert!(!hkp::set_body_shape(graph, body, root).unwrap());
    assert!(!hkp::set_body_shape(graph, body, gone).unwrap());
    assert!(!hkp::set_body_name(graph, tree, "h0").unwrap());
    assert_eq!(hkp::body_name(graph, tree), None);
    assert_eq!(hkp::body_name(graph, gone), None);
    assert!(!hkp::is_supported(graph, gone));
    assert!(!hkp::is_supported(graph, body));

    let other = HavokDocument::read(&fixture("ds2.hkx"), &profile::DS2, None).unwrap();
    assert!(hkp::copy_object(&other.objects, trees(&other)[0], graph).is_err());
}

/// DES has files of Havok 5.5 and a few of 5.1, whose types come from another registry. A shape of either can model one
/// for the other.
#[test]
fn shapes_move_between_havok_versions_of_des() {
    let new = fixture("des.hkx");
    let version = new.windows(9).position(|bytes| bytes == b"Havok-5.5").unwrap();
    let mut old = new.clone();
    old[version + 8] = b'1';
    let files = [new, old].map(|data| HavokDocument::read(&data, &profile::DES, None).unwrap());
    for to in &files {
        let [from_new, from_old] = files.each_ref().map(|from| {
            let mut document = to.clone();
            let model = hkp::copy_object(&from.objects, trees(from)[0], &mut document.objects).unwrap();
            let built = edit(&mut document, "small", model).unwrap().unwrap();
            let body = document.objects.objects_of("hkpRigidBody").next().unwrap().0;
            assert!(hkp::set_body_shape(&mut document.objects, body, built.shape).unwrap());
            document.write().unwrap()
        });
        assert!(from_new == from_old);
        assert!(from_new != to.write().unwrap());
    }
    assert_ne!(files[0].profile, files[1].profile);
}

/// The old shape is left as it was, for undo, and a file with an edit is the same after going back.
#[test]
fn an_edit_can_be_undone() {
    for (name, game) in FILES {
        let host = fixture(&format!("{name}.hkx"));
        let mut document = HavokDocument::read(&host, game, None).unwrap();
        let before = document.write().unwrap();
        assert!(before == host, "{name}");
        let body = document.objects.objects_of("hkpRigidBody").next().unwrap().0;
        let old = document.objects[body].record("collidable").unwrap().pointer("shape").unwrap().unwrap();
        for kind in ["moved", "small"] {
            let built = edit(&mut document, kind, old).unwrap().unwrap();
            assert!(hkp::set_body_shape(&mut document.objects, body, built.shape).unwrap());
            assert!(document.write().unwrap() != before, "{name}");
            assert!(hkp::set_body_shape(&mut document.objects, body, old).unwrap());
            assert!(document.write().unwrap() == before, "{name}");
        }
    }
}

#[test]
fn a_replaced_mesh_is_not_shown() {
    let shown = |document: &HavokDocument| {
        let mut meshes = submeshes(&document.objects).meshes;
        meshes.sort_by_key(|mesh| mesh.iter().map(|v| [v.x, v.y, v.z].map(f32::to_bits)).collect::<Vec<_>>());
        meshes
    };
    for (name, game) in FILES {
        let mut document = HavokDocument::read(&fixture(&format!("{name}.hkx")), game, None).unwrap();
        for body in document.objects.objects_of("hkpRigidBody").map(|(id, _)| id).collect::<Vec<_>>() {
            let old = document.objects[body].record("collidable").unwrap().pointer("shape").unwrap().unwrap();
            let Ok(Some(built)) = edit(&mut document, "moved", old) else { continue };
            hkp::set_body_shape(&mut document.objects, body, built.shape).unwrap();
        }
        let written = HavokDocument::read(&document.write().unwrap(), game, None).unwrap();
        assert!(document.objects.len() > written.objects.len(), "{name}: nothing was replaced");
        assert!(shown(&document) == shown(&written), "{name}");
    }
}

/// Damaged files give errors or other shapes, but never a panic.
#[test]
fn damaged_files_are_survived() {
    let mut built = 0;
    for (name, game) in FILES {
        let data = fixture(&format!("{name}.hkx"));
        let mut random = Rng(8);
        for _ in 0..150 {
            let mut damaged = data.clone();
            for _ in 0..1 + random.below(6) {
                let at = random.below(data.len() as i32) as usize;
                damaged[at] = [0, 1, 0x7F, 0x80, 0xFF, damaged[at] ^ 1 << random.below(8)][random.below(6) as usize];
            }
            let Ok(mut document) = HavokDocument::read(&damaged, game, None) else { continue };
            for tree in trees(&document) {
                for kind in ["moved", "small"] {
                    built += u32::from(matches!(edit(&mut document, kind, tree), Ok(Some(_))));
                }
            }
        }
    }
    assert!(built > 1000, "only {built} shapes could be built");
}
