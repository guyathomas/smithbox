//! Compares what is told of bodies, and what is done to their meshes and shapes, with the C# application
//! (tauri/parity-app, CollisionShapes.cs). Both write the same lines from the same random numbers.

use std::fmt::Write;
use std::path::PathBuf;

use sb_collision::mesh::CollisionBody;
use sb_collision::shapes::{self, BuiltShape, Mesh, ShapeKind};
use sb_havok::{profile, HavokDocument, HavokProfile, ObjectGraph, Record};
use sb_hkgeom::collision::{bodies, Body, BodyRef};
use sb_io::{Quaternion, Vector3};

fn file(path: &str) -> Vec<u8> {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), path].iter().collect();
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn fixture(name: &str) -> Vec<u8> {
    file(&format!("tests/fixtures/shapes/{name}"))
}

#[test]
fn hknp_games_match() {
    let games = [("ds3", &profile::DS3), ("bb", &profile::BB), ("sdt", &profile::SDT), ("er", &profile::ER)];
    for (name, profile) in games.into_iter().chain([("ac6", &profile::AC6)]) {
        Run::new(name, profile, false, fixture(&format!("{name}.hkx"))).run();
    }
}

#[test]
fn hkp_games_match() {
    let games = [("des", &profile::DES), ("ds1", &profile::DS1), ("ds2", &profile::DS2), ("ds2s", &profile::DS2S)];
    for (name, profile) in games.into_iter().chain([("ds1r", &profile::DS1R)]) {
        let host = file(&format!("../sb-hkgeom/tests/fixtures/mopp_build/{name}.hkx"));
        Run::new(name, profile, true, host).run();
    }
}

/// Two bodies have one shape. Editing the first twice leaves the second as it was, and undoing it gives the file as it was.
#[test]
fn an_edit_is_undone_and_changes_one_body() {
    let hosts = [("ds3", &profile::DS3), ("bb", &profile::BB), ("sdt", &profile::SDT), ("er", &profile::ER)];
    let hosts = hosts.into_iter().chain([("ac6", &profile::AC6)]).map(|(name, p)| (fixture(&format!("{name}.hkx")), p));
    let hkp = [("des", &profile::DES), ("ds1", &profile::DS1), ("ds2", &profile::DS2), ("ds2s", &profile::DS2S)];
    let hkp = hkp.into_iter().chain([("ds1r", &profile::DS1R)]);
    let hkp = hkp.map(|(name, p)| (file(&format!("../sb-hkgeom/tests/fixtures/mopp_build/{name}.hkx")), p));
    for (host, profile) in hosts.chain(hkp) {
        let mut document = HavokDocument::read(&host, profile, None).unwrap();
        if let [Body { at: BodyRef::RigidBody(only), .. }] = bodies(&document.objects).unwrap()[..] {
            let copy = document.objects[only].clone();
            document.objects.add(copy);
        }
        let [first, second] = [0, 1].map(|i| bodies(&document.objects).unwrap()[i].at);
        let old = bodies(&document.objects).unwrap()[0].shape.unwrap();
        assert!(shapes::set_shape(&mut document.objects, second, old).unwrap());
        let before = document.write().unwrap();

        let decode =
            |graph: &ObjectGraph, i: usize| CollisionBody::decode(graph, &bodies(graph).unwrap()[i]).unwrap().unwrap();
        let is_hkp = matches!(first, BodyRef::RigidBody(_));
        let [mut moved, shared] = [0, 1].map(|i| decode(&document.objects, i));
        for paint in [false, true] {
            let drawn = moved.geometry_versions().to_vec();
            moved.offset_vertices(&[(0, Vector3::splat(0.5))]);
            assert_ne!(moved.geometry_versions(), drawn);
            let (count, drawn) = (moved.triangles().len(), moved.geometry_versions().to_vec());
            assert!(!paint || moved.set_material(count - 1, 77));
            assert_eq!(moved.geometry_versions(), drawn);
            let (input, graph) = (moved.build_input(), &mut document.objects);
            let shape = bodies(graph).unwrap()[0].shape.unwrap();
            let built = if is_hkp && !paint {
                shapes::move_hkp_vertices(graph, shape, &input.vertices, &input.triangles, &input.keys)
            } else {
                shapes::build_mesh(graph, shape, input.mesh())
            };
            assert!(shapes::set_shape(graph, first, built.unwrap().unwrap().shape).unwrap());
            moved = decode(graph, 0);
            assert_eq!(moved.material_counts().contains_key(&77), paint);
            let other = decode(graph, 1);
            assert_ne!(moved.vertices(), other.vertices());
            assert_eq!((other.vertices(), other.materials()), (shared.vertices(), shared.materials()));
        }
        assert_ne!(document.write().unwrap(), before);

        assert!(shapes::set_shape(&mut document.objects, first, old).unwrap());
        assert!(document.write().unwrap() == before, "{}", profile.game);
    }
}

/// splitmix64
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ z >> 31
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }

    fn real(&mut self, range: f32) -> f32 {
        ((self.next() >> 40) as i32 - (1 << 23)) as f32 / (1 << 23) as f32 * range
    }

    fn point(&mut self, range: f32) -> Vector3 {
        let (x, y) = (self.real(range), self.real(range));
        Vector3::new(x, y, self.real(range))
    }

    fn material(&mut self) -> u32 {
        [1, 20, 301, 0][self.below(4)]
    }
}

fn bits(v: Vector3) -> String {
    format!("{:08X} {:08X} {:08X}", v.x.to_bits(), v.y.to_bits(), v.z.to_bits())
}

/// The count of numbers and their hash (FNV-1a over 32 bits at a time).
fn hash(values: impl IntoIterator<Item = u32>) -> String {
    let (mut count, mut hash) = (0, 0xCBF2_9CE4_8422_2325u64);
    for value in values {
        count += 1;
        hash = (hash ^ u64::from(value)).wrapping_mul(0x0100_0000_01B3);
    }
    format!("{count}:{hash:016X}")
}

fn hash_triangles(triangles: &[[i32; 3]]) -> String {
    hash(triangles.iter().flatten().map(|&corner| corner as u32))
}

fn hash_points(points: &[Vector3]) -> String {
    hash(points.iter().flat_map(|v| [v.x, v.y, v.z]).map(f32::to_bits))
}

fn hash_weights(weights: &[(usize, f32)]) -> String {
    hash(weights.iter().flat_map(|&(v, weight)| [v as u32, weight.to_bits()]))
}

/// As C# writes it.
fn yes(value: bool) -> &'static str {
    if value {
        "True"
    } else {
        "False"
    }
}

/// A hilly square of quads, with a material for each triangle.
fn terrain(random: &mut Rng, size: i32) -> (Vec<Vector3>, Vec<[i32; 3]>, Vec<u32>) {
    let points = (0..=size).flat_map(|x| (0..=size).map(move |z| (x as f32 * 1.5, z as f32 * 1.5)));
    let vertices = points.map(|(x, z)| Vector3::new(x, random.real(0.5), z)).collect();
    let corners = (0..size).flat_map(|x| (0..size).map(move |z| x * (size + 1) + z));
    let triangles: Vec<_> = corners.flat_map(|c| [[c, c + 1, c + size + 2], [c, c + size + 2, c + size + 1]]).collect();
    let materials = (0..triangles.len()).map(|_| random.material()).collect();
    (vertices, triangles, materials)
}

fn points(random: &mut Rng, set: usize) -> Vec<Vector3> {
    let axis = random.point(1.0);
    let rotation = Quaternion::new(axis.x, axis.y, axis.z, 1.0).normalize();
    let corner = |c: usize| Vector3::new((c & 1) as f32, (2 * (c >> 1 & 1)) as f32, (3 * (c >> 2)) as f32);
    match set {
        0 => (0..8).map(|c| corner(c).rotate(rotation)).collect(),
        1 => (0..30).map(|_| random.point(5.0)).collect(),
        2 => (0..900).map(|_| random.point(1.0).normalize() * 40.0).collect(),
        3 => (0..9).map(|_| random.point(5.0) * Vector3::new(1.0, 0.0, 1.0)).collect(),
        _ => (0..12).map(|_| random.point(0.2)).collect(),
    }
}

struct Run {
    name: &'static str,
    profile: &'static HavokProfile,
    is_hkp: bool,
    host: Vec<u8>,
    lines: String,
}

macro_rules! line {
    ($run:expr, $($format:tt)*) => {
        writeln!($run.lines, $($format)*).unwrap()
    };
}

impl Run {
    fn new(name: &'static str, profile: &'static HavokProfile, is_hkp: bool, host: Vec<u8>) -> Self {
        Self { name, profile, is_hkp, host, lines: String::new() }
    }

    fn read(&self) -> HavokDocument {
        HavokDocument::read(&self.host, self.profile, None).unwrap()
    }

    /// The file with only one of its bodies.
    fn single(&self, body: usize) -> (HavokDocument, Body) {
        let mut document = self.read();
        let system = document.objects.objects_of("hknpPhysicsSystemData").next().map(|(id, _)| id);
        if let Some(system) = system {
            let bodies = document.objects[system].list_mut::<Record>("bodyCinfos").unwrap();
            *bodies = vec![bodies.swap_remove(body)];
        }
        let body = bodies(&document.objects).unwrap().remove(0);
        (document, body)
    }

    fn save(&mut self, suffix: &str, document: &HavokDocument) {
        self.compare();
        let (actual, expected) = (document.write().unwrap(), fixture(&format!("{}_{suffix}.hkx", self.name)));
        let difference = actual.iter().zip(&expected).position(|(a, b)| a != b);
        assert_eq!((actual.len(), difference), (expected.len(), None), "{}: {suffix}", self.name);
    }

    /// Compares the lines so far with those of C#.
    fn compare(&self) {
        let expected = String::from_utf8(fixture(&format!("{}.txt", self.name))).unwrap();
        for (i, (actual, expected)) in self.lines.lines().zip(expected.lines()).enumerate() {
            assert_eq!(actual, expected, "{} line {}", self.name, i + 1);
        }
        assert!(self.lines.len() <= expected.len(), "{}: too many lines", self.name);
    }

    fn summary(&mut self, name: &str, graph: &ObjectGraph) {
        let is_template = yes(shapes::template_body(graph).unwrap().is_some());
        let is_replaceable = yes(shapes::replaceable_body(graph).unwrap().is_some());
        let needs_template = yes(shapes::body_needing_template(graph).unwrap().is_some());
        line!(self, "{name} {is_template} {is_replaceable} {needs_template}");
    }

    fn describe(&mut self, body: BodyRef, graph: &ObjectGraph) {
        let bodies = bodies(graph).unwrap();
        let body = bodies.iter().find(|other| other.at == body).unwrap();
        let name = shapes::body_name(graph, body.at).unwrap_or("-");
        let motion = shapes::body_motion(graph, body.at).unwrap();
        let is_dynamic = yes(shapes::is_dynamic(graph, body.at));
        let mass = shapes::body_mass(graph, body).to_bits();
        let (mut kind, mut kinds, mut supported, mut decodable) = (ShapeKind::CompressedMesh, 1, false, false);
        if let Some(shape) = body.shape {
            kind = shapes::shape_kind(graph, shape).unwrap();
            kinds = shapes::buildable_kinds(graph, shape).len();
            supported = shapes::is_supported(graph, shape);
            decodable = shapes::is_decodable_mesh(graph, shape);
        }
        let (supported, decodable) = (yes(supported), yes(decodable));
        let replaceable = shapes::can_replace_body(graph, body).map_or("None".into(), |how| format!("{how:?}"));
        line!(
            self,
            "body {name} {motion} {is_dynamic} {mass:08X} {kind:?} {kinds} {supported} {decodable} {replaceable}"
        );
    }

    fn put(&mut self, body: BodyRef, built: Option<BuiltShape>, graph: &mut ObjectGraph) {
        let Some(built) = built else {
            line!(self, "not built");
            return;
        };
        let keys = hash(built.keys.iter().map(|key| key.unwrap_or(u32::MAX)));
        line!(self, "built {keys} {}", yes(shapes::set_shape(graph, body, built.shape).unwrap()));
    }

    fn state(&mut self, mesh: &CollisionBody) {
        let indices = hash_triangles(mesh.triangles());
        let [materials, original_materials, keys] =
            [mesh.materials(), mesh.original_materials(), mesh.keys()].map(|values| hash(values.iter().copied()));
        let counts = hash(mesh.material_counts().iter().flat_map(|(&material, &count)| [material, count as u32]));
        let (vertices, original_vertices) = (hash_points(mesh.vertices()), hash_points(mesh.original_vertices()));
        line!(
            self,
            "mesh {vertices} {original_vertices} {indices} {materials} {original_materials} {keys} {counts} {} {} {} {}",
            mesh.repainted_count(),
            yes(mesh.is_geometry_edited()),
            yes(mesh.is_edited()),
            hash(mesh.material_versions().iter().copied()),
        );
        let (min, max) = mesh.bounds();
        line!(self, "bounds {} {}", bits(min), bits(max));
    }

    fn edit(&mut self, random: &mut Rng, mesh: &mut CollisionBody) {
        self.state(mesh);
        line!(self, "placed {}", bits(Vector3::ONE.transform(mesh.transform())));
        let vertex_count = mesh.vertices().len();
        for i in 0..12 {
            let origin = random.point(12.0);
            let target = mesh.vertices()[random.below(vertex_count)] + random.point(0.5);
            let down = Vector3::new(0.0, -1.0, 0.0);
            let direction = if i % 4 == 0 { down } else { (target - origin).normalize() };
            match mesh.ray_cast(origin, direction) {
                Some((triangle, distance)) => {
                    let nearest = mesh.nearest_corner(triangle, target).unwrap();
                    line!(self, "ray {triangle} {:08X} {nearest}", distance.to_bits());
                }
                None => line!(self, "ray"),
            }
        }

        for i in 0..4 {
            let center = mesh.vertices()[random.below(vertex_count)] + random.point(0.3);
            let radius = if i == 3 { 0.0 } else { 1.0 + random.real(1.0) };
            let falloff = mesh.brush_falloff(center, radius);
            let linked = hash_weights(&mesh.linked_falloff(center, 0.5, radius));
            let near = hash(mesh.triangles_near(center, radius).into_iter().map(|t| t as u32));
            line!(self, "near {} {linked} {near}", hash_weights(&falloff));
            mesh.move_vertices(&falloff, random.point(0.5));
        }
        let far = Vector3::splat(500.0);
        line!(self, "far {} {}", mesh.brush_falloff(far, 3.0).len(), mesh.triangles_near(far, 3.0).len());
        self.state(mesh);

        mesh.offset_vertices(&[]);
        let offsets = [(); 3].map(|_| (random.below(vertex_count), random.point(0.2)));
        mesh.offset_vertices(&offsets);
        for _ in 0..2 {
            let triangle = random.below(mesh.triangles().len());
            let [a, ..] = mesh.triangle(triangle).unwrap();
            mesh.set_vertex(mesh.triangles()[triangle][1] as usize, a);
        }

        let changed = (0..10).filter(|_| {
            let triangle = random.below(mesh.triangles().len());
            mesh.set_material(triangle, random.material())
        });
        line!(self, "painted {}", changed.count());
        self.state(mesh);
    }

    fn run(mut self) {
        let mut random = Rng(self.name.len() as u64);
        let mut document = self.read();
        let graph = &mut document.objects;
        let refs: Vec<_> = bodies(graph).unwrap().iter().map(|body| body.at).collect();
        self.summary("document", graph);
        for &body in &refs {
            self.describe(body, graph);
        }
        if self.is_hkp {
            for motion in (0..12u32).rev() {
                let body = refs[0].record_mut(graph).unwrap();
                body.record_mut("motion").unwrap().set("type", motion).unwrap();
                self.describe(refs[0], graph);
            }
        }

        for &at in refs.iter().take(6) {
            let decode = |graph: &ObjectGraph| {
                let body = bodies(graph).unwrap().into_iter().find(|body| body.at == at).unwrap();
                (CollisionBody::decode(graph, &body).unwrap(), body.shape)
            };
            let (Some(mut mesh), Some(shape)) = decode(graph) else {
                line!(self, "no mesh");
                continue;
            };
            self.edit(&mut random, &mut mesh);
            let input = mesh.build_input();
            let (vertices, indices) = (hash_points(&input.vertices), hash_triangles(&input.triangles));
            let [materials, keys] = [&input.materials, &input.keys].map(|values| hash(values.iter().copied()));
            line!(self, "input {vertices} {indices} {materials} {keys}");
            let moved =
                shapes::move_hkp_vertices(graph, shape, &input.vertices, &input.triangles, &input.keys).unwrap();
            let was_moved = moved.is_some();
            self.put(at, moved, graph);
            if !was_moved || mesh.repainted_count() > 0 {
                let shape = decode(graph).1.unwrap();
                let built = shapes::build_mesh(graph, shape, input.mesh()).unwrap();
                self.put(at, built, graph);
            }
            self.state(&decode(graph).0.unwrap());
            mesh.reset();
            self.state(&mesh);
        }
        self.save("edited", &document);

        document = self.read();
        let graph = &mut document.objects;
        for i in 0..10 {
            let kind = if i % 2 == 0 { ShapeKind::Box } else { ShapeKind::ConvexHull };
            let body = bodies(graph).unwrap().swap_remove(i / 2 % refs.len());
            let Some(shape) = body.shape else { continue };
            let points = points(&mut random, i / 2);
            let triangles: Vec<_> = points.iter().map(|_| [0; 3].map(|_| random.below(points.len()) as i32)).collect();
            let mesh = Mesh { vertices: &points, triangles: &triangles, materials: &[] };
            let mass = shapes::body_mass(graph, &body);
            let built = shapes::build_shape(graph, shape, kind, mesh, mass).unwrap();
            self.put(body.at, built, graph);
            self.describe(body.at, graph);
        }
        if !self.is_hkp {
            self.save("convex", &document);
        }

        for size in [5, 50] {
            let (mut document, body) = self.single(0);
            let (vertices, triangles, materials) = terrain(&mut random, size);
            let mesh = Mesh { vertices: &vertices, triangles: &triangles, materials: &materials };
            let is_template = yes(shapes::template_body(&document.objects).unwrap().is_some());
            let name = (size == 5).then_some("h1234B1");
            let made = shapes::make_new_collision(&mut document.objects, "001234", mesh, name).unwrap();
            line!(self, "new {is_template} {}", yes(made));
            self.describe(body.at, &document.objects);
            let body = bodies(&document.objects).unwrap().remove(0);
            let mut mesh = CollisionBody::decode(&document.objects, &body).unwrap().unwrap();
            self.edit(&mut random, &mut mesh);
            if size == 5 {
                self.save("new", &document);
            } else {
                self.hash_file(&document);
            }
        }

        let (mut document, body) = self.single(4);
        let graph = &mut document.objects;
        if self.is_hkp {
            let (shape, _) = graph.objects_of("hkpBoxShape").next().unwrap();
            assert!(shapes::set_shape(graph, body.at, shape).unwrap());
        }
        self.summary("other", graph);
        self.describe(body.at, graph);
        let (vertices, triangles, materials) = terrain(&mut random, 3);
        let mesh = Mesh { vertices: &vertices, triangles: &triangles, materials: &materials };
        line!(self, "new {}", yes(shapes::make_new_collision(graph, "001234", mesh, None).unwrap()));
        let shape = bodies(graph).unwrap()[0].shape.unwrap();
        let built = shapes::build_mesh(graph, shape, mesh).unwrap();
        self.put(body.at, built, graph);
        let template = self.read();
        let template_shape = bodies(&template.objects).unwrap()[0].shape.unwrap();
        let built = shapes::build_shape_from_template(graph, &template.objects, template_shape, mesh).unwrap();
        self.put(body.at, built, graph);
        self.describe(body.at, graph);
        self.hash_file(&document);
        self.limits();

        self.compare();
        assert_eq!(self.lines.len(), fixture(&format!("{}.txt", self.name)).len(), "{}: lines are missing", self.name);
    }

    /// A flat mesh with distances that are equal or just at a radius, whose materials have zeroes of either sign, and
    /// which is then moved but not painted.
    fn limits(&mut self) {
        let (mut document, body) = self.single(0);
        let graph = &mut document.objects;
        let (mut vertices, mut triangles, mut materials) = (Vec::new(), Vec::new(), Vec::new());
        for i in 0..16 {
            triangles.push([0, 1, 2].map(|corner| vertices.len() as i32 + corner));
            let (corners, y) =
                if i % 2 == 0 { ([(0, 0), (0, 1), (1, 1)], 0.0) } else { ([(0, 0), (1, 1), (1, 0)], -0.0) };
            vertices.extend(corners.map(|(x, z)| Vector3::new((i / 2 % 4 + x) as f32, y, (i / 8 + z) as f32)));
            materials.push(if i % 2 == 0 { 1 } else { 20 });
        }
        let mesh = Mesh { vertices: &vertices, triangles: &triangles, materials: &materials };
        let built = shapes::build_mesh(graph, body.shape.unwrap(), mesh).unwrap();
        self.put(body.at, built, graph);

        let body = bodies(graph).unwrap().remove(0);
        let mut mesh = CollisionBody::decode(graph, &body).unwrap().unwrap();
        self.state(&mesh);
        let [a, b, c] = mesh.triangle(0).unwrap();
        let falloff = hash_weights(&mesh.brush_falloff(a, 1.0));
        let linked = hash_weights(&mesh.linked_falloff(a, 1.5, -1.0));
        let near = hash(mesh.triangles_near(a, 0.0).into_iter().map(|t| t as u32));
        line!(self, "near {falloff} {linked} {near}");
        let [across, along] = [c, b].map(|end| mesh.nearest_corner(0, (a + end) / 2.0).unwrap());
        line!(self, "nearest {across} {along}");
        for direction in [Vector3::new(0.0, -1.0, 0.0), Vector3::new(1.0, -2e-6, 0.0)] {
            match mesh.ray_cast(Vector3::new(1.0, 0.0, 1.0) - direction, direction) {
                Some((triangle, distance)) => line!(self, "ray {triangle} {:08X}", distance.to_bits()),
                None => line!(self, "ray"),
            }
        }

        // So thin that it nearly has no area
        mesh.set_vertex(mesh.triangles()[0][1] as usize, a + Vector3::new(0.0, 0.0, 6e-6));
        let (input, shape) = (mesh.build_input(), body.shape.unwrap());
        let (vertices, indices) = (hash_points(&input.vertices), hash_triangles(&input.triangles));
        let [materials, keys] = [&input.materials, &input.keys].map(|values| hash(values.iter().copied()));
        line!(self, "input {vertices} {indices} {materials} {keys}");
        let moved = shapes::move_hkp_vertices(graph, shape, &input.vertices, &input.triangles, &input.keys).unwrap();
        let built = moved.or_else(|| shapes::build_mesh(graph, shape, input.mesh()).unwrap());
        self.put(body.at, built, graph);
        let body = bodies(graph).unwrap().remove(0);
        self.state(&CollisionBody::decode(graph, &body).unwrap().unwrap());
        self.hash_file(&document);
    }

    fn hash_file(&mut self, document: &HavokDocument) {
        line!(self, "file {}", hash(document.write().unwrap().into_iter().map(u32::from)));
    }
}
