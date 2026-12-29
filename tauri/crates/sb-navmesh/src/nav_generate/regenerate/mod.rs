//! Regenerate both navigation sets as one connected surface per set. Reachability, labels, cuts and links
//! are computed before any model is replaced. Applying the preview produces a new map plus the undo records.

mod apply;
mod current;
mod grid;
mod split;

use super::{finite, generate, links};
use crate::nav_model::{
    mesh::edges_of, EditError, EditResult, FileChange, NavGenParameters, NavMeshExt, NavigationMap, NavmeshSet,
    RemapResult,
};
use crate::nav_rules::user_edges::UserLink;
use current::Current;
use grid::{Collision, Faces};
use indexmap::{IndexMap, IndexSet};
use sb_havok::HavokDocument;
use sb_hkgeom::nav::NavMesh;
use sb_io::Vector3;
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;

pub use apply::{apply, NodeBankPlacements};
pub const DEFAULT_CURRENT_FACE_HEIGHT: f32 = 3.;
pub type Neighbours<'a> = dyn Fn(&str) -> Option<&'a NavigationMap> + 'a;

#[derive(Debug, Clone)]
pub struct Input {
    pub triangles: Vec<Vector3>,
    /// A collision model id per triangle. A negative id indicates an asset surface with no model of its own.
    pub sources: Vec<i32>,
    pub materials: Vec<u32>,
    pub seeds: Vec<Vector3>,
    pub n: NavGenParameters,
    pub o: NavGenParameters,
    pub seed_from_current: bool,
    pub keep_face_data: bool,
    pub derive_face_data: bool,
    pub keep_models: bool,
    pub current_face_height: f32,
    pub reach_over_links: bool,
    pub keep_links: bool,
    pub stitch_neighbours: bool,
    pub snap_borders: bool,
}

impl Default for Input {
    fn default() -> Self {
        Self {
            triangles: vec![],
            sources: vec![],
            materials: vec![],
            seeds: vec![],
            n: NavGenParameters { links: true, ..NavGenParameters::default_n() },
            o: NavGenParameters::default_o(),
            seed_from_current: true,
            keep_face_data: true,
            derive_face_data: true,
            keep_models: true,
            current_face_height: DEFAULT_CURRENT_FACE_HEIGHT,
            reach_over_links: false,
            keep_links: true,
            stitch_neighbours: true,
            snap_borders: true,
        }
    }
}

impl Input {
    pub fn add(&mut self, vertices: &[Vector3], source: i32, materials: &[u32]) {
        for (i, triangle) in vertices.as_chunks::<3>().0.iter().enumerate() {
            self.triangles.extend_from_slice(triangle);
            self.sources.push(source);
            self.materials.push(materials.get(i).copied().unwrap_or(u32::MAX));
        }
    }
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct SetReport {
    pub generated: usize,
    pub kept: usize,
    pub seeds_placed: usize,
    pub seeds: usize,
    pub models: usize,
    pub under_assets_only: usize,
    pub links: usize,
    pub links_across_models: usize,
    pub landing_faces_moved: usize,
    pub links_kept: usize,
    pub links_generated: usize,
    pub link_errors: Vec<String>,
    pub links_no_face: usize,
    pub links_same_face: usize,
    pub links_pruned: usize,
    pub cut_edges: usize,
    pub face_data_kept: usize,
    pub face_data_derived: usize,
    pub borders: usize,
    pub border_vertices: usize,
}

#[derive(Debug, Clone)]
pub struct Whole {
    pub mesh: NavMesh,
    pub kept: IndexSet<usize>,
}

#[derive(Debug, Clone)]
pub struct Regenerated {
    pub map: NavigationMap,
    pub files: Vec<FileChange>,
    pub changes: RemapResult,
    pub sets: IndexMap<NavmeshSet, SetReport>,
    pub whole: IndexMap<NavmeshSet, Whole>,
    pub replaced: usize,
    pub added: usize,
    pub removed: usize,
    pub skipped: Vec<i32>,
    pub connections: usize,
    pub gates: usize,
    pub node_bank_faces_kept: usize,
    pub node_bank_faces_dropped: usize,
    pub cross_map_connections: usize,
    pub neighbours_not_loaded: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
struct Cut {
    model_a: i32,
    face_a: usize,
    edge_a: usize,
    model_b: i32,
    face_b: usize,
    edge_b: usize,
}

#[derive(Debug, Clone)]
pub struct Prepared {
    source: NavigationMap,
    template: Arc<HavokDocument>,
    sets: IndexMap<NavmeshSet, SetReport>,
    whole: IndexMap<NavmeshSet, Whole>,
    meshes: IndexMap<NavmeshSet, IndexMap<i32, NavMesh>>,
    cuts: IndexMap<NavmeshSet, Vec<Cut>>,
    current_face_height: f32,
    stitch_neighbours: bool,
}

impl Prepared {
    pub fn sets(&self) -> &IndexMap<NavmeshSet, SetReport> {
        &self.sets
    }
    pub fn whole(&self) -> &IndexMap<NavmeshSet, Whole> {
        &self.whole
    }

    /// A preview is invalid if a model, its file or a cross-map connection changed during generation.
    pub fn matches(&self, map: &NavigationMap) -> bool {
        map.map_id == self.source.map_id
            && map.name_base == self.source.name_base
            && std::ptr::eq(map.profile, self.source.profile)
            && map.nva == self.source.nva
            && map.nvcs == self.source.nvcs
            && map.files.len() == self.source.files.len()
            && map.files.iter().zip(&self.source.files).all(|((key, f), (old_key, old))| {
                key == old_key
                    && f.name == old.name
                    && f.binder_id == old.binder_id
                    && f.mesh_id == old.mesh_id
                    && f.has_mediator == old.has_mediator
                    && Arc::ptr_eq(&old.document, &f.document)
                    && f.mesh == old.mesh
            })
    }
}

const BAD_INPUT: EditError = EditError::Refused("MAP_Navigation_Regenerate_Error_Input");
const TEMPLATE: EditError = EditError::Refused("MAP_Navigation_Regenerate_Error_Template");

pub fn run(map: &NavigationMap, input: &Input, neighbours: Option<&Neighbours<'_>>) -> EditResult<Regenerated> {
    apply(prepare(map, input)?, neighbours)
}

pub fn prepare(map: &NavigationMap, input: &Input) -> EditResult<Prepared> {
    if map.models().iter().any(|m| !m.quarters.is_empty()) {
        return Err(EditError::Refused("MAP_Navigation_Regenerate_Error_Quarters"));
    }
    let file = super::file::template_file(map).ok_or(TEMPLATE)?;
    let template = file.mesh.as_ref().ok_or(TEMPLATE)?;
    if input.triangles.len() < 3
        || input.triangles.len() != input.sources.len().saturating_mul(3)
        || input.materials.len() != input.sources.len()
        || !input.current_face_height.is_finite()
        || input.current_face_height < 0.
        || !input.triangles.iter().chain(&input.seeds).copied().all(finite)
    {
        return Err(BAD_INPUT);
    }
    let mut prepared = Prepared {
        source: map.clone(),
        template: file.document.clone(),
        sets: IndexMap::new(),
        whole: IndexMap::new(),
        meshes: IndexMap::new(),
        cuts: IndexMap::new(),
        current_face_height: input.current_face_height,
        stitch_neighbours: input.stitch_neighbours,
    };
    let geometry = Collision::new(&input.triangles);
    for &set in map.profile.sets() {
        let p = if set == NavmeshSet::N { &input.n } else { &input.o };
        let borders = if input.snap_borders { current::borders(map, set) } else { Vec::new() };
        let mut report = SetReport { borders: borders.len(), ..Default::default() };
        let settings = NavGenParameters { links: false, borders, ..p.clone() };
        let generated = generate(&input.triangles, &settings, Some(template), &[])?;
        let mut mesh = generated.mesh;
        report.generated = mesh.faces.len();
        report.border_vertices = generated.stats.border_vertices;
        let mut links = if p.links { links::find(&mesh, &input.triangles, p)?.links } else { vec![] };
        report.links_generated = links.len();
        let current = Current::new(map, set)?;
        let mut seeds = input.seeds.clone();
        if input.seed_from_current {
            seeds.extend(current.grid.centres.iter().step_by(10).map(|&v| v + Vector3::new(0., 0.3, 0.)));
        }
        report.seeds = seeds.len();
        let mut faces = Faces::default();
        for f in 0..mesh.faces.len() {
            faces.add(mesh.face_corners(f)?)?
        }
        let reachable_links = if input.reach_over_links { links.as_slice() } else { &[] };
        let kept = reachable(&mesh, reachable_links, &seeds, &faces, &mut report);
        let mut labels = label(&mesh, &kept, &faces, &geometry, &current, input, &mut report);
        assign_data(&mut mesh, &labels, &faces, &geometry, &current, input, &mut report);
        if input.keep_links {
            links = current::merge(map, set, &faces, &labels, links, &mut report)?
        }
        // The two endpoints of a user link must live in the same model. Move a landing at most once.
        let mut moved = HashSet::new();
        for link in &links {
            let (from, to) = (link.from_face, link.to_face);
            if labels[from] < 0
                || labels[to] < 0
                || labels[from] == labels[to]
                || moved.contains(&from)
                || !moved.insert(to)
            {
                continue;
            }
            labels[to] = labels[from];
            report.landing_faces_moved += 1;
        }
        let (models, cuts) = split::run(&mesh, &labels, &links, &mut report)?;
        prepared.sets.insert(set, report);
        prepared.whole.insert(set, Whole { mesh, kept });
        prepared.meshes.insert(set, models);
        prepared.cuts.insert(set, cuts);
    }
    Ok(prepared)
}

fn adjacent(mesh: &NavMesh, f: usize) -> impl Iterator<Item = usize> + '_ {
    edges_of(&mesh.faces[f]).map(|k| mesh.edges[k as usize].opposite_face as usize).filter(|&i| i < mesh.faces.len())
}

fn reachable(
    mesh: &NavMesh,
    links: &[UserLink],
    seeds: &[Vector3],
    faces: &Faces,
    report: &mut SetReport,
) -> IndexSet<usize> {
    let mut linked = vec![Vec::new(); mesh.faces.len()];
    for l in links {
        linked[l.from_face].push(l.to_face);
        if l.bidirectional {
            linked[l.to_face].push(l.from_face)
        }
    }
    let mut seen = IndexSet::new();
    let mut open = VecDeque::new();
    for &seed in seeds {
        let Some(f) = faces.under(seed, 2., 0.5) else { continue };
        report.seeds_placed += 1;
        if seen.insert(f) {
            open.push_back(f)
        }
    }
    while let Some(f) = open.pop_front() {
        for v in adjacent(mesh, f).chain(linked[f].iter().copied()) {
            if seen.insert(v) {
                open.push_back(v)
            }
        }
    }
    report.kept = seen.len();
    seen
}

fn label(
    mesh: &NavMesh,
    keep: &IndexSet<usize>,
    faces: &Faces,
    geometry: &Collision,
    current: &Current,
    input: &Input,
    report: &mut SetReport,
) -> Vec<i32> {
    let mut labels = vec![-1; mesh.faces.len()];
    let mut pending = Vec::new();
    let height = input.current_face_height;
    for &f in keep {
        let centre = faces.centres[f];
        if input.keep_models {
            if let Some(old) = current.grid.under(centre, height, height) {
                labels[f] = current.model[old];
                continue;
            }
        }
        if let Some(t) = geometry.below(centre, 3., |_| true) {
            labels[f] = input.sources[t];
            if labels[f] < 0 {
                if let Some(under) = geometry.below(centre, 30., |i| input.sources[i] >= 0) {
                    labels[f] = input.sources[under]
                }
            }
        }
        if labels[f] < 0 {
            pending.push(f)
        }
    }
    report.under_assets_only = pending.len();
    let mut open: VecDeque<_> = keep.iter().copied().filter(|&f| labels[f] >= 0).collect();
    while let Some(f) = open.pop_front() {
        for other in adjacent(mesh, f) {
            if labels[other] < 0 && keep.contains(&other) {
                labels[other] = labels[f];
                open.push_back(other)
            }
        }
    }
    let mut labelled: Vec<_> =
        keep.iter().copied().filter(|&f| labels[f] >= 0).map(|f| (faces.centres[f], labels[f])).collect();
    if labelled.is_empty() {
        for t in (0..input.sources.len()).step_by(16).filter(|&t| input.sources[t] >= 0) {
            let v = &input.triangles[t * 3..];
            labelled.push(((v[0] + v[1] + v[2]) / 3., input.sources[t]));
        }
    }
    for f in pending {
        if labels[f] >= 0 {
            continue;
        }
        let mut distance = f32::MAX;
        for &(point, model) in &labelled {
            let d = point.distance_squared(faces.centres[f]);
            if d < distance {
                labels[f] = model;
                distance = d
            }
        }
    }
    labels
}

fn assign_data(
    mesh: &mut NavMesh,
    labels: &[i32],
    faces: &Faces,
    geometry: &Collision,
    current: &Current,
    input: &Input,
    report: &mut SetReport,
) {
    for (f, &model) in labels.iter().enumerate() {
        if model < 0 {
            continue;
        }
        let point = faces.centres[f];
        let mut data = 0;
        if input.derive_face_data {
            if let Some(t) = geometry.below(point, 1.5, |_| true) {
                if input.materials[t] != u32::MAX {
                    data = match input.materials[t] % 100 {
                        7 => 0x1000,
                        43 | 46 => 0x20000,
                        _ => 0,
                    };
                    if data != 0 {
                        report.face_data_derived += 1
                    }
                }
            }
        }
        if input.keep_face_data {
            if let Some(old) = current.grid.under(point, input.current_face_height, input.current_face_height) {
                data = current.data[old];
                report.face_data_kept += 1;
            }
        }
        mesh.face_data[f * mesh.face_data_striding as usize] = data;
    }
}
