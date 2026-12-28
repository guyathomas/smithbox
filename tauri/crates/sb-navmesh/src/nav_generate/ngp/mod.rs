//! Whole-map generation for DS2. The number and order of mesh slots remain the same as the MSB parts.
//! Current flags are sampled without copying door, ladder, rope or drop strips onto ordinary ground.

mod grid;
mod whole;

use super::{finite, generate_polygons};
use crate::nav_model::{EditError, EditResult, NavGenParameters};
use crate::nav_ngp::{self, flags, strips::with_ladder, MAX_ELEMENTS};
pub use grid::FaceGrid;
use sb_io::{Error, Vector3};
use sb_nav::{
    ngp::{Face, Mesh},
    Ngp,
};
use std::collections::HashMap;
use whole::Whole;

#[derive(Debug, Clone)]
pub struct Input {
    pub triangles: Vec<Vector3>,
    pub groups: Vec<i32>,
    pub seeds: Vec<Vector3>,
    pub mesh_groups: Vec<i32>,
    pub parameters: NavGenParameters,
    pub seed_from_current: bool,
    pub keep_meshes: bool,
    pub keep_flags: bool,
    pub mark_steep: bool,
    pub steep_slope: f32,
    pub seed_triangles: Vec<bool>,
}

impl Default for Input {
    fn default() -> Self {
        Self {
            triangles: vec![],
            groups: vec![],
            seeds: vec![],
            mesh_groups: vec![],
            parameters: nav_ngp::default_parameters(),
            seed_from_current: true,
            keep_meshes: true,
            keep_flags: true,
            mark_steep: true,
            steep_slope: 50.,
            seed_triangles: vec![],
        }
    }
}
impl Input {
    pub fn add(&mut self, vertices: &[Vector3], group: i32, seed: bool) {
        for triangle in vertices.as_chunks::<3>().0 {
            self.triangles.extend_from_slice(triangle);
            self.groups.push(group);
            self.seed_triangles.push(seed);
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub generated: usize,
    pub kept: usize,
    pub seeds: usize,
    pub seeds_placed: usize,
    pub by_current: usize,
    pub by_collision: usize,
    pub by_spread: usize,
    pub by_nearest: usize,
    pub dropped: usize,
    pub seeded_by_collision: usize,
    pub contour_used: f32,
    pub flags_kept: usize,
    pub steep: usize,
    /// None for a mesh that kept its original data.
    pub mesh_faces: Vec<Option<usize>>,
}

impl Report {
    pub fn kept_as_before(&self) -> usize {
        self.mesh_faces.iter().filter(|v| v.is_none()).count()
    }
}

fn most_common(samples: &[u32], key: impl Fn(u32) -> u32) -> u32 {
    let mut best = 0;
    let mut count = 0;
    for &v in samples {
        let group = key(v);
        let hits = samples.iter().filter(|&&s| key(s) == group).count();
        if hits > count {
            count = hits;
            best = group
        }
    }
    best
}

fn classify(input: &Input, current: &Ngp, grid: &FaceGrid, [a, b, c]: [Vector3; 3], report: &mut Report) -> u32 {
    let mut flags = flags::DEFAULT_LEVEL;
    if input.keep_flags {
        let centre = (a + b + c) / 3.;
        let samples: Vec<_> = [centre, (centre + a) / 2., (centre + b) / 2., (centre + c) / 2.]
            .into_iter()
            .filter_map(|p| grid.at(p, 1., 1.).map(|(m, f, _)| current.meshes[m].face_flags[f]))
            .collect();
        if !samples.is_empty() {
            let level = most_common(&samples, |v| v & flags::LEVEL);
            let kind = most_common(&samples, |v| match v & flags::TYPE {
                0x08 | 0x10 | 0x18 | 0x20 | 0x28 | 0x30 | 0x40 => 0,
                kind => kind,
            });
            flags = flags::with_type(level, kind);
            report.flags_kept += 1;
        }
    }
    if input.mark_steep && flags & flags::TYPE == 0 {
        let n = (b - a).cross(c - a);
        let length = n.length();
        let slope =
            if length < 1e-6 { 0. } else { (n.y.abs() / length).clamp(0., 1.).acos() * 180. / std::f32::consts::PI };
        if slope >= input.steep_slope {
            flags = flags::with_type(flags, 0x40);
            report.steep += 1;
        }
    }
    flags
}

const LIMIT: &str = "MAP_Navigation_Ngp_Regen_Error_Limit";
const BAD_INPUT: EditError = EditError::Refused("MAP_Navigation_Ngp_Regen_Error_Input");

/// A strongly contoured mesh can outgrow the 15-bit edge index. Double the error at most three times, then
/// make a last attempt without contour splitting. The caller's requested settings remain unchanged.
pub fn run(current: &Ngp, input: &Input) -> EditResult<(Ngp, Report)> {
    if input.triangles.len() < 3
        || input.triangles.len() != input.groups.len().saturating_mul(3)
        || input.groups.len() != input.seed_triangles.len()
        || !input.steep_slope.is_finite()
        || !input.seeds.iter().copied().all(finite)
    {
        return Err(BAD_INPUT);
    }
    let mut p = NavGenParameters { links: false, ..input.parameters.clone() };
    let mut attempt = 0;
    loop {
        match run_once(current, input, &p) {
            Err(EditError::Refused(LIMIT)) if p.contour_error > 0. => {
                p.contour_error = if attempt < 3 { p.contour_error * 2. } else { 0. };
                attempt += 1;
            }
            result => return result,
        }
    }
}

fn run_once(current: &Ngp, input: &Input, p: &NavGenParameters) -> EditResult<(Ngp, Report)> {
    let generated = generate_polygons(&input.triangles, p, &[])?;
    let whole = Whole::new(generated.polygons);
    let mut report = Report { generated: whole.faces.len(), contour_used: p.contour_error, ..Default::default() };
    let mut grid = FaceGrid::default();
    let mut seeds = input.seeds.clone();
    for (m, mesh) in current.meshes.iter().enumerate() {
        if mesh.face_flags.len() != mesh.faces.len() || !mesh.vertices.iter().copied().all(finite) {
            return Err(Error::invalid_data("Invalid NGP mesh before regeneration").into());
        }
        for f in 0..mesh.faces.len() {
            let points =
                nav_ngp::corners(mesh, f).ok_or_else(|| Error::invalid_data("Invalid NGP face before regeneration"))?;
            grid.add(m, f, points);
            if input.seed_from_current && f % 5 == 0 {
                let [a, b, c] = points;
                seeds.push((a + b + c) / 3.);
            }
        }
    }
    let reached = whole.reachable(input, &seeds, &mut report);
    let labels = whole.assign(input, current, &grid, &reached, &mut report);
    let mut groups = vec![Vec::new(); current.meshes.len()];
    for (f, label) in labels.into_iter().enumerate() {
        if let Some(m) = label {
            groups[m].push(f)
        }
    }

    let mut ngp = current.clone();
    let mut changed = vec![];
    for (m, faces) in groups.into_iter().enumerate() {
        if faces.is_empty() {
            report.mesh_faces.push(None);
            continue;
        }
        if faces.len() > MAX_ELEMENTS {
            return Err(EditError::Refused(LIMIT));
        }
        let mut mesh = Mesh { runtime_slot: current.meshes[m].runtime_slot, ..Default::default() };
        let mut index = HashMap::new();
        for f in faces {
            let ids = whole.faces[f].map(|v| {
                *index.entry(v).or_insert_with(|| {
                    mesh.vertices.push(whole.vertices[v]);
                    mesh.vertices.len() - 1
                })
            });
            if mesh.vertices.len() > MAX_ELEMENTS {
                return Err(EditError::Refused(LIMIT));
            }
            let [v1, v2, v3] = ids.map(|i| i as i16);
            mesh.faces.push(Face { v1, v2, v3, ..Default::default() });
            mesh.face_flags.push(classify(input, current, &grid, whole.corners(f), &mut report));
        }
        if !nav_ngp::within_limits(&mesh) {
            return Err(EditError::Refused(LIMIT));
        }
        report.mesh_faces.push(Some(mesh.faces.len()));
        ngp.meshes[m] = mesh;
        changed.push(m);
    }
    if changed.is_empty() {
        return Err(EditError::Refused("MAP_Navigation_Ngp_Regen_Error_Nothing"));
    }
    Ok((nav_ngp::rebuild_owned(ngp, &changed, false)?, report))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ladders {
    pub both: usize,
    pub one: usize,
    pub failed: usize,
}

pub fn with_ladders(mut ngp: Ngp, ladders: impl IntoIterator<Item = (Vector3, Vector3, f32)>) -> (Ngp, Ladders) {
    let mut counts = Ladders::default();
    for (foot, forward, top) in ladders {
        match with_ladder(&ngp, foot, forward, top, None) {
            Err(_) => counts.failed += 1,
            Ok((next, strip)) => {
                ngp = next;
                if strip.bottom_joined && strip.top_joined {
                    counts.both += 1
                } else if strip.bottom_joined || strip.top_joined {
                    counts.one += 1
                }
            }
        }
    }
    (ngp, counts)
}
