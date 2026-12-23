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
        let hash = values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .fold(0xcbf29ce484222325u64, |hash, byte| (hash ^ byte as u64).wrapping_mul(0x100000001b3));
        if values.len() == expected.count && format!("{hash:016x}") == expected.hash {
            return Ok(());
        }
        let mut message = format!("{}: {} values in C#, {} here", self.step, expected.count, values.len());
        if let Some(expected) = &expected.values {
            let first = expected.iter().zip(&values).position(|(a, b)| a != b).unwrap_or(expected.len());
            let from = first.saturating_sub(4);
            let around = |values: &[i32]| values[from.min(values.len())..(from + 12).min(values.len())].to_vec();
            message += &format!("; first at {first}: {:?} in C#, {:?} here", around(expected), around(&values));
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
    let Some(bounds) = &case.bounds else { return Err("C# couldn't even start".into()) };
    let bounds = vectors(bounds);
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

    let verts = vectors(&case.vertices);
    let tris: Vec<[u32; 3]> = (0..verts.len() as u32 / 3).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect();
    let areas = mark_walkable_triangles(config.walkable_slope_angle, &verts, &tris, config.walkable_area_mod);
    let Some(mut areas) = checker.result("areas", areas)? else { return Ok(()) };
    let walkable = tris.len() - case.blocked;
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
            area_mod: AreaModification::NULL,
        })
        .collect();
    // All in one go, which must end as the single steps do
    let built = build(&volumes, &config, unfiltered);
    if built.is_err() != case.error.is_some() {
        return Err(format!("build: {built:?}, but C# fails at {:?}", case.error));
    }

    let compact = CompactHeightfield::new(config.walkable_height, config.walkable_climb, &solid);
    let Some(mut compact) = checker.result("compact", compact)? else { return Ok(()) };
    let cells = compact.cells.iter().flat_map(|cell| [if cell.count == 0 { 0 } else { cell.index }, cell.count]);
    let open = compact.spans.iter().zip(&compact.areas).flat_map(|(span, &area)| [span.y, span.h, span.con, area]);
    checker.same(cells.chain(open).collect())?;

    let done = erode_walkable_area(config.walkable_radius, &mut compact);
    let Some(()) = checker.result("eroded", done)? else { return Ok(()) };
    checker.same(compact.areas.clone())?;

    let done =
        volumes.iter().try_for_each(|v| mark_convex_poly_area(&v.verts, v.hmin, v.hmax, v.area_mod, &mut compact));
    let Some(()) = checker.result("volumes", done)? else { return Ok(()) };
    checker.same(compact.areas.clone())?;

    let done = build_distance_field(&mut compact);
    let Some(()) = checker.result("distance", done)? else { return Ok(()) };
    checker.same(compact.dist.iter().copied().chain([compact.max_distance]).collect())?;

    let done = build_regions(&mut compact, config.min_region_area, config.merge_region_area);
    let Some(()) = checker.result("regions", done)? else { return Ok(()) };
    checker.same(compact.spans.iter().map(|span| span.reg).chain([compact.max_regions]).collect())?;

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

pub fn check_file(path: &Path) {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let lines: Vec<&str> = text.lines().collect();
    assert!(!lines.is_empty(), "{} has no cases", path.display());
    let next = AtomicUsize::new(0);
    let failed = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |threads| threads.get()) {
            scope.spawn(|| {
                while let Some(line) = lines.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let case: Case = serde_json::from_str(line)
                        .unwrap_or_else(|e| panic!("{}: {e}", line.chars().take(80).collect::<String>()));
                    if let Err(error) = check(&case) {
                        failed.lock().unwrap().push(format!("{}: {error}", case.name));
                    }
                }
            });
        }
    });
    let failed = failed.into_inner().unwrap();
    let first = &failed[..failed.len().min(20)];
    assert!(first.is_empty(), "{} of {} cases differ:\n{}", failed.len(), lines.len(), first.join("\n"));
}
