//! Runs the cases of a fixture and compares every step with what C# got.

use sb_recast::*;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    name: String,
    settings: CaseSettings,
    /// Three values for each corner, three corners for each triangle.
    vertices: Vec<Float>,
    /// How many triangles at the end are blockers.
    blocked: usize,
    volumes: Vec<Volume>,
    bounds: Option<Vec<Float>>,
    steps: BTreeMap<String, Values>,
    mesh: Option<Mesh>,
    /// The step that C# couldn't do.
    error: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CaseSettings {
    cell_size: Float,
    cell_height: Float,
    agent_max_slope: Float,
    agent_height: Float,
    agent_radius: Float,
    agent_max_climb: Float,
    region_min_size: i32,
    region_merge_size: i32,
    edge_max_len: Float,
    edge_max_error: Float,
    verts_per_poly: i32,
    border_size: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Volume {
    outline: Vec<Float>,
    min_y: Float,
    max_y: Float,
    area: i32,
    mask: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Values {
    count: usize,
    hash: String,
    values: Option<Vec<i32>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Mesh {
    bounds: Vec<Float>,
    vertices: usize,
    polygons: usize,
}

/// JSON has no number for those that aren't finite, so C# writes their names.
#[derive(Deserialize)]
#[serde(untagged)]
enum Float {
    Number(f64),
    Name(String),
}

impl Float {
    fn get(&self) -> f32 {
        match self {
            Self::Number(value) => *value as f32,
            Self::Name(name) => name.parse().unwrap(),
        }
    }
}

fn vectors(values: &[Float]) -> Vec<sb_io::Vector3> {
    values.as_chunks::<3>().0.iter().map(|v| sb_io::Vector3::new(v[0].get(), v[1].get(), v[2].get())).collect()
}

fn bits(v: sb_io::Vector3) -> [u32; 3] {
    [v.x, v.y, v.z].map(f32::to_bits)
}

/// Compares the steps of one case, in order.
struct Checker<'a> {
    case: &'a Case,
    step: &'static str,
}

impl Checker<'_> {
    /// The result of a step, or `None` if C# couldn't do it either.
    fn result<T>(&mut self, step: &'static str, result: sb_io::Result<T>) -> Result<Option<T>, String> {
        self.step = step;
        match (result, self.case.error.as_deref() == Some(step)) {
            (Ok(value), false) => Ok(Some(value)),
            (Err(_), true) => Ok(None),
            (Ok(_), true) => Err(format!("{step}: only C# fails")),
            (Err(error), false) => Err(format!("{step}: only fails here: {error}")),
        }
    }

    fn same(&self, values: Vec<i32>) -> Result<(), String> {
        let expected = self.case.steps.get(self.step).ok_or_else(|| format!("{}: not in C#", self.step))?;
        expected.compare(&values).map_err(|e| format!("{}: {e}", self.step))
    }
}

impl Values {
    fn compare(&self, values: &[i32]) -> Result<(), String> {
        let hash = values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .fold(0xcbf29ce484222325u64, |hash, byte| (hash ^ byte as u64).wrapping_mul(0x100000001b3));
        if values.len() == self.count && format!("{hash:016x}") == self.hash {
            return Ok(());
        }
        let mut message = format!("{} values in C#, {} here", self.count, values.len());
        if let Some(expected) = &self.values {
            let first = expected.iter().zip(values).position(|(a, b)| a != b).unwrap_or(expected.len());
            let from = first.saturating_sub(4);
            let around = |values: &[i32]| values[from.min(values.len())..(from + 12).min(values.len())].to_vec();
            message += &format!("; first at {first}: {:?} in C#, {:?} here", around(expected), around(values));
        }
        Err(message)
    }
}

fn spans(heightfield: &Heightfield) -> Vec<i32> {
    let mut values = Vec::new();
    for column in heightfield.columns() {
        values.extend(column.flat_map(|span| [span.smin, span.smax, span.area]));
        values.push(-1);
    }
    values
}

fn mesh_values(mesh: &PolyMesh) -> Vec<i32> {
    let verts = mesh.verts.iter().flatten();
    verts.chain(&mesh.polys).chain(&mesh.regs).chain(&mesh.areas).copied().collect()
}

fn check(case: &Case) -> Result<(), String> {
    let mut checker = Checker { case, step: "config" };
    let s = &case.settings;
    let settings = Settings {
        cell_size: s.cell_size.get(),
        cell_height: s.cell_height.get(),
        agent_max_slope: s.agent_max_slope.get(),
        agent_height: s.agent_height.get(),
        agent_radius: s.agent_radius.get(),
        agent_max_climb: s.agent_max_climb.get(),
        region_min_size: s.region_min_size,
        region_merge_size: s.region_merge_size,
        edge_max_len: s.edge_max_len.get(),
        edge_max_error: s.edge_max_error.get(),
        verts_per_poly: s.verts_per_poly,
    };
    let config = Config::new(&settings);
    let verts = vectors(&case.vertices);
    let walkable = verts.len() / 3 - case.blocked;
    let Some(bounds) = &case.bounds else { return Err("C# couldn't even start".into()) };
    let bounds = vectors(bounds);
    // Those of what is walkable; the generator makes them higher for blockers
    let mut own = sb_recast::bounds(&verts[..walkable * 3]).map_err(|e| e.to_string())?;
    if case.blocked > 0 {
        (own.0.y, own.1.y) = (bounds[0].y, bounds[1].y);
    }
    if [own.0, own.1].map(bits) != [bounds[0], bounds[1]].map(bits) {
        return Err(format!("bounds: {bounds:?} in C#, {own:?} here"));
    }
    let size = Heightfield::grid_size(bounds[0], bounds[1], config.cs);
    checker.same(vec![
        config.walkable_height,
        config.walkable_climb,
        config.walkable_radius,
        config.max_edge_len,
        config.min_region_area,
        config.merge_region_area,
        size.0,
        size.1,
    ])?;

    let tris: Vec<[u32; 3]> = (0..verts.len() as u32 / 3).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect();
    let areas = mark_walkable_triangles(config.walkable_slope_angle, &verts, &tris, config.walkable_area_mod);
    let Some(mut areas) = checker.result("areas", areas)? else { return Ok(()) };
    areas[walkable..].fill(NULL_AREA);
    checker.same(areas.clone())?;

    let solid =
        Heightfield::new(size, bounds[0], bounds[1], config.cs, config.ch, s.border_size).and_then(|mut solid| {
            rasterize_triangles(&verts, &tris, &areas, &mut solid, config.walkable_climb)?;
            Ok(solid)
        });
    let Some(mut solid) = checker.result("rasterized", solid)? else { return Ok(()) };
    checker.same(spans(&solid))?;
    let unfiltered = solid.clone();

    filter_low_hanging_walkable_obstacles(config.walkable_climb, &mut solid);
    checker.result("lowHanging", Ok(()))?;
    checker.same(spans(&solid))?;
    filter_ledge_spans(config.walkable_height, config.walkable_climb, &mut solid);
    checker.result("ledges", Ok(()))?;
    checker.same(spans(&solid))?;
    filter_walkable_low_height_spans(config.walkable_height, &mut solid);
    checker.result("lowHeight", Ok(()))?;
    checker.same(spans(&solid))?;

    let volumes: Vec<ConvexVolume> = case
        .volumes
        .iter()
        .map(|volume| ConvexVolume {
            verts: volume
                .outline
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| sb_io::Vector3::new(p[0].get(), 0.0, p[1].get()))
                .collect(),
            hmin: volume.min_y.get(),
            hmax: volume.max_y.get(),
            area_mod: AreaModification { value: volume.area, mask: volume.mask },
        })
        .collect();
    // All in one go, which must end as the single steps do
    let built = build(&volumes, &config, unfiltered);
    if built.is_err() != case.error.is_some() {
        return Err(format!("build: {built:?}, but C# fails at {:?}", case.error));
    }

    let compact = CompactHeightfield::new(config.walkable_height, config.walkable_climb, &solid);
    let Some(mut compact) = checker.result("compact", compact)? else { return Ok(()) };
    let cells = compact.cells().iter().flat_map(|&[index, count]| [if count == 0 { 0 } else { index }, count]);
    let open = compact.spans().iter().zip(compact.areas()).flat_map(|(span, &area)| [span.y, span.h, span.con, area]);
    checker.same(cells.chain(open).collect())?;

    let done = erode_walkable_area(config.walkable_radius, &mut compact);
    let Some(()) = checker.result("eroded", done)? else { return Ok(()) };
    checker.same(compact.areas().to_vec())?;

    let done =
        volumes.iter().try_for_each(|v| mark_convex_poly_area(&v.verts, v.hmin, v.hmax, v.area_mod, &mut compact));
    let Some(()) = checker.result("volumes", done)? else { return Ok(()) };
    checker.same(compact.areas().to_vec())?;

    let done = build_distance_field(&mut compact);
    let Some(()) = checker.result("distance", done)? else { return Ok(()) };
    checker.same(compact.dist().iter().copied().chain([compact.max_distance()]).collect())?;

    let done = build_regions(&mut compact, config.min_region_area, config.merge_region_area);
    let Some(()) = checker.result("regions", done)? else { return Ok(()) };
    checker.same(compact.spans().iter().map(|span| span.reg).chain([compact.max_regions()]).collect())?;

    let contours = build_contours(&compact, config.max_simplification_error, config.max_edge_len);
    let Some(contours) = checker.result("contours", contours)? else { return Ok(()) };
    let values = contours.conts.iter().flat_map(|contour| {
        [contour.reg, contour.area, contour.verts.len() as i32]
            .into_iter()
            .chain(contour.verts.iter().flatten().copied())
    });
    checker.same(values.collect())?;

    let mesh = build_poly_mesh(&contours, config.max_verts_per_poly);
    let Some(mesh) = checker.result("mesh", mesh)? else { return Ok(()) };
    checker.same(mesh_values(&mesh))?;
    let expected = case.mesh.as_ref().ok_or("C# has no mesh")?;
    let bounds = vectors(&expected.bounds);
    if [mesh.bmin, mesh.bmax].map(bits) != [bounds[0], bounds[1]].map(bits) {
        return Err(format!("bounds: {bounds:?} in C#, {:?} here", (mesh.bmin, mesh.bmax)));
    }
    if (mesh.verts.len(), mesh.npolys()) != (expected.vertices, expected.polygons) {
        return Err("The mesh has other sizes".into());
    }
    if built.ok().map(|built| mesh_values(&built)) != Some(mesh_values(&mesh)) {
        return Err("build: differs from its steps".into());
    }
    Ok(())
}

/// Runs a check on every line of a file, on all processors.
fn check_lines(path: &Path, check: impl Fn(&str) -> Result<(), String> + Sync) {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let lines: Vec<&str> = text.lines().collect();
    assert!(!lines.is_empty(), "{} has no cases", path.display());
    let next = AtomicUsize::new(0);
    let failed = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |threads| threads.get()) {
            scope.spawn(|| {
                while let Some(line) = lines.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Err(error) = check(line) {
                        failed.lock().unwrap().push(error);
                    }
                }
            });
        }
    });
    let failed = failed.into_inner().unwrap();
    let first = &failed[..failed.len().min(20)];
    assert!(first.is_empty(), "{} of {} cases differ:\n{}", failed.len(), lines.len(), first.join("\n"));
}

pub fn check_file(path: &Path) {
    check_lines(path, |line| {
        let case: Case = serde_json::from_str(line).map_err(|e| e.to_string())?;
        check(&case).map_err(|e| format!("{}: {e}", case.name))
    });
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MeshCase {
    name: String,
    border: i32,
    width: i32,
    height: i32,
    nvp: i32,
    /// None where there are too many for a fixture: `large_contours` has them.
    contours: Option<Vec<MeshContour>>,
    /// None where C# fails.
    mesh: Option<Values>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MeshContour {
    reg: i32,
    area: i32,
    verts: Vec<i32>,
}

/// The same contours as `RecastMeshes.Large` in the generator.
fn large_contours(name: &str) -> Vec<Contour> {
    let contour = |corners: Vec<(i32, i32)>| Contour {
        verts: corners.into_iter().map(|(x, z)| [x, 5, z, 0]).collect(),
        reg: 1,
        area: WALKABLE_AREA,
    };
    let triangles =
        || (0..21_843).map(|i| (i % 200 * 3, i / 200 * 3)).map(|(x, z)| contour(vec![(x, z), (x, z + 2), (x + 2, z)]));
    match name {
        "strips" => (0..650)
            .map(|i| contour((0..50).map(|x| (x, i + 1)).chain((0..50).rev().map(|x| (x, i))).collect()))
            .collect(),
        "65533 corners" => triangles().chain([contour(vec![(0, 900), (0, 902), (2, 902), (2, 900)])]).collect(),
        "65534 corners" => {
            triangles().chain([contour(vec![(0, 900), (0, 902), (1, 902), (2, 902), (2, 900)])]).collect()
        }
        _ => panic!("{name} has no contours"),
    }
}

pub fn check_meshes(path: &Path) {
    check_lines(path, |line| {
        let case: MeshCase = serde_json::from_str(line).map_err(|e| e.to_string())?;
        let conts = match case.contours {
            Some(contours) => contours
                .into_iter()
                .map(|c| Contour { verts: c.verts.as_chunks().0.to_vec(), reg: c.reg, area: c.area })
                .collect(),
            None => large_contours(&case.name),
        };
        let set = ContourSet {
            conts,
            bmin: sb_io::Vector3::default(),
            bmax: sb_io::Vector3::default(),
            cs: 0.3,
            ch: 0.2,
            width: case.width,
            height: case.height,
            border_size: case.border,
            max_error: 1.3,
        };
        match (build_poly_mesh(&set, case.nvp), case.mesh) {
            (Ok(mesh), Some(expected)) => expected.compare(&mesh_values(&mesh)),
            (Err(_), None) => Ok(()),
            (Ok(_), None) => Err("only C# fails".into()),
            (Err(error), Some(_)) => Err(format!("only fails here: {error}")),
        }
        .map_err(|e| format!("{}: {e}", case.name))
    });
}
