//! Generating the navmeshes of a whole map anew, from the collision of its parts.
//!
//! - One mesh is generated for the map. Faces that can't be walked to are left out.
//! - Each face goes to the navmesh model that is there now, or else to that of the collision under it.
//! - The mesh is split into these models, with connections and gates between them.
//! - What the old navmeshes knew is kept where the new ones have a face: the data of faces, links, node banks, and the
//!   connections to other maps.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_havok::HavokDocument;
use sb_hkgeom::nav::{edge_flags, NavEdge, NavFace, NavMesh};
use sb_io::{Result, Vector2, Vector3};
use sb_nav::nva::NodeBankFace;

use super::grid::{height_at, Cells, Triangle};
use super::links::{self, FoundLinks};
use super::mesh::bounds;
use super::polygon::{flat, sides};
use super::{file, mesh};
use crate::nav_model::edit::{self, ModelEdit};
use crate::nav_model::map::{entries_mut, entry_to_map};
use crate::nav_model::mesh::{edge, edges_of};
use crate::nav_model::{
    gates, max, EditError, EditResult, FileChange, NavGenParameters, NavMeshExt, NavigationMap, NavmeshSet,
    RemapResult, NO_FACE,
};
use crate::nav_rules::user_edges::{self, UserEdgeLink, DEFAULT_CLEARANCE};
use crate::nav_rules::validator::Neighbours;
use crate::nav_stitch::plan::{self, StitchPlan, StitchRequest};
use crate::nav_stitch::StitchEnd;

/// How far above or below a new face the old one is looked for, in metres.
pub const DEFAULT_CURRENT_FACE_HEIGHT: f32 = 3.0;

/// The collision of a map's parts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RegenCollision {
    triangles: Vec<Triangle>,
    /// The ModelID of the collision that each triangle is of
    models: Vec<Option<i32>>,
    materials: Vec<Option<u32>>,
}

/// The collision of a map, and how to make navmeshes of it.
#[derive(Debug, Clone, PartialEq)]
pub struct RegenInput {
    pub collision: RegenCollision,
    /// Places that one can walk from
    pub seeds: Vec<Vector3>,
    pub n: NavGenParameters,
    pub o: NavGenParameters,
    /// Takes places of the current navmeshes as seeds too
    pub seeds_from_current: bool,
    pub keeps_face_data: bool,
    /// Gives faces the data for the material under them
    pub derives_face_data: bool,
    /// Gives faces to the model that is there now
    pub keeps_models: bool,
    pub current_face_height: f32,
    /// Whether what can only be reached over a link is kept
    pub reaches_over_links: bool,
    pub keeps_links: bool,
    /// Joins the navmeshes with those of the other maps
    pub joins_neighbours: bool,
    /// Moves the outline onto the edges that are joined to other maps now
    pub snaps_borders: bool,
}

impl Default for RegenInput {
    fn default() -> Self {
        Self {
            collision: RegenCollision::default(),
            seeds: Vec::new(),
            n: NavGenParameters { links: true, ..NavGenParameters::default_n() },
            o: NavGenParameters::default_o(),
            seeds_from_current: true,
            keeps_face_data: true,
            derives_face_data: true,
            keeps_models: true,
            current_face_height: DEFAULT_CURRENT_FACE_HEIGHT,
            reaches_over_links: false,
            keeps_links: true,
            joins_neighbours: true,
            snaps_borders: true,
        }
    }
}

impl RegenCollision {
    /// Adds the triangles of a part: with the ModelID of a collision, or `None` for an asset. A triangle without a material
    /// has none known.
    pub fn add(&mut self, triangles: &[Triangle], model: Option<i32>, materials: &[u32]) {
        self.triangles.extend(triangles);
        self.models.resize(self.triangles.len(), model);
        let materials = materials.iter().copied().map(Some).chain(std::iter::repeat(None));
        self.materials.extend(materials.take(triangles.len()));
    }

    pub fn triangles(&self) -> &[Triangle] {
        &self.triangles
    }
}

impl RegenInput {
    fn parameters(&self, set: NavmeshSet) -> &NavGenParameters {
        match set {
            NavmeshSet::N => &self.n,
            NavmeshSet::O => &self.o,
        }
    }
}

/// What was done for a set, for its report.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RegenReport {
    /// The faces of the whole mesh, and those of them that were kept
    pub generated: usize,
    pub kept: usize,
    pub seeds: usize,
    /// The seeds that are over a face
    pub seeds_placed: usize,
    pub models: usize,
    /// The faces that have only assets under them
    pub under_assets_only: usize,
    pub links: usize,
    pub links_across_models: usize,
    /// Faces that went to the model of the link that lands on them
    pub landing_faces_moved: usize,
    pub links_kept: usize,
    pub links_generated: usize,
    /// The models whose links couldn't be added: the ModelID, the name of the text that says why, and how many
    pub link_errors: Vec<(i32, &'static str, usize)>,
    /// Links of the current navmeshes that were not kept: an end isn't over a face, both are over one, or a face went
    pub links_no_face: usize,
    pub links_same_face: usize,
    pub links_pruned: usize,
    pub cut_edges: usize,
    pub face_data_kept: usize,
    pub face_data_derived: usize,
    /// The edges that are joined to other maps now, and the corners that were moved onto them
    pub borders: usize,
    pub border_vertices: usize,
}

/// An edge between two models: the ModelID, face and edge on both sides.
type CutEdge = [(i32, i32, i32); 2];

/// The new navmeshes of a set.
#[derive(Debug, Clone, PartialEq)]
pub struct PreparedSet {
    pub set: NavmeshSet,
    pub report: RegenReport,
    /// The mesh before it was split, and which of its faces are kept
    pub whole: NavMesh,
    pub kept: HashSet<usize>,
    /// By ModelID
    meshes: IndexMap<i32, NavMesh>,
    cuts: Vec<CutEdge>,
}

/// New navmeshes that aren't in the map yet.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub sets: Vec<PreparedSet>,
    template: Arc<HavokDocument>,
}

/// A face of a current navmesh.
struct CurrentFace {
    corners: Vec<Vector3>,
    centre: Vector3,
    data: u32,
    model_id: i32,
}

/// Generates the navmeshes of a map without changing it. This is the slow part.
pub fn prepare(map: &NavigationMap, input: &RegenInput) -> EditResult<Prepared> {
    if map.models().iter().any(|model| !model.quarters.is_empty()) {
        return Err(EditError::Refused("MAP_Navigation_Regenerate_Error_Quarters"));
    }
    let template = file::find_template(map)?.ok_or(EditError::Refused("MAP_Navigation_Regenerate_Error_Template"))?;
    let template_mesh = NavMesh::read(&template.objects, crate::nav_model::tree::first_mesh(&template.objects)?)?;
    if input.collision.triangles.is_empty() {
        return Err(EditError::Refused("MAP_Navigation_Regenerate_Error_Input"));
    }
    let collision = CollisionGrid::new(&input.collision);
    let sets = map.profile.sets().iter().map(|&set| prepare_set(map, input, set, &template_mesh, &collision));
    Ok(Prepared { sets: sets.collect::<EditResult<_>>()?, template })
}

fn prepare_set(
    map: &NavigationMap,
    input: &RegenInput,
    set: NavmeshSet,
    template: &NavMesh,
    collision: &CollisionGrid,
) -> EditResult<PreparedSet> {
    let p = input.parameters(set);
    let borders = if input.snaps_borders { current_borders(map, set) } else { Vec::new() };
    let mut report = RegenReport { borders: borders.len(), ..RegenReport::default() };
    let parameters = NavGenParameters { links: false, borders, ..p.clone() };
    let generated = mesh(&input.collision.triangles, &parameters, Some(template), &[])?;
    let mut whole = generated.mesh;
    report.generated = whole.faces.len();
    report.border_vertices = generated.counts.bordered;

    let FoundLinks { mut links, .. } =
        if p.links { links::find(&whole, &input.collision.triangles, p)? } else { FoundLinks::default() };
    let current = current_faces(map, set)?;
    let mut seeds = input.seeds.clone();
    if input.seeds_from_current {
        seeds.extend(current.iter().step_by(10).map(|face| face.centre + Vector3::new(0.0, 0.3, 0.0)));
    }
    report.seeds = seeds.len();
    let corners = (0..whole.faces.len()).map(|f| whole.face_corners(f)).collect::<Result<_>>()?;
    let faces = FaceGrid::new(corners);
    let links_to_use = if input.reaches_over_links { &links[..] } else { &[] };
    let kept;
    (kept, report.seeds_placed) = reachable(&whole, links_to_use, &seeds, &faces)?;
    report.kept = kept.len();

    let current_grid = FaceGrid::new(current.iter().map(|face| face.corners.clone()).collect());
    let current_at = |at: Vector3| {
        let height = input.current_face_height;
        Some(&current[current_grid.under(at, height, height)?])
    };
    let kept_model = |at: Vector3| current_at(at).filter(|_| input.keeps_models).map(|face| face.model_id);
    let mut labels;
    (labels, report.under_assets_only) = label(&whole, &kept, collision, &kept_model)?;
    for f in 0..whole.faces.len() {
        if labels[f].is_none() {
            continue;
        }
        let centre = whole.face_centre(f)?;
        let mut data = 0;
        let below = collision.below(centre, 1.5, |_| true).filter(|_| input.derives_face_data);
        if let Some(material) = below.and_then(|t| input.collision.materials[t]) {
            data = match material % 100 {
                7 => 0x1000,
                43 | 46 => 0x20000,
                _ => 0,
            };
            report.face_data_derived += usize::from(data != 0);
        }
        if let Some(face) = current_at(centre).filter(|_| input.keeps_face_data) {
            data = face.data;
            report.face_data_kept += 1;
        }
        whole.face_data[f] = data as i32;
    }

    report.links_generated = links.len();
    if input.keeps_links {
        links = keep_links(current_links(map, set)?, links, &labels, &faces, &mut report);
    }
    // The links of the games stay within their navmesh. So the face where one lands goes to the model it starts from, and is
    // connected to its old neighbours. A face goes once, and a later link that would need it to go again is left out
    let mut moved = HashSet::new();
    for link in &links {
        let [from, to] = [link.from_face, link.to_face];
        let is_across = labels[from].is_some() && labels[to].is_some() && labels[from] != labels[to];
        if is_across && !moved.contains(&from) && moved.insert(to) {
            labels[to] = labels[from];
            report.landing_faces_moved += 1;
        }
    }

    let Split { mut meshes, new_faces, cuts } = split(&whole, &labels)?;
    report.cut_edges = cuts.len();
    report.models = meshes.len();
    for (&model, mesh) in &mut meshes {
        let mut own = Vec::new();
        for link in links.iter().filter(|link| labels[link.from_face] == Some(model)) {
            if labels[link.to_face] == Some(model) {
                let [from_face, to_face] = [link.from_face, link.to_face].map(|f| new_faces[f]);
                own.push(UserEdgeLink { from_face, to_face, ..*link });
            } else if labels[link.to_face].is_some() {
                report.links_across_models += 1;
            }
        }
        if own.is_empty() {
            continue;
        }
        match user_edges::add_all(mesh, false, &own) {
            Ok(_) => report.links += own.len(),
            Err(EditError::Refused(why)) => report.link_errors.push((model, why, own.len())),
            Err(error) => return Err(error),
        }
    }
    Ok(PreparedSet { set, report, whole, kept: kept.into_iter().collect(), meshes, cuts })
}

/// A link of a current navmesh, in the map.
struct CurrentLink {
    from: Vector3,
    to: Vector3,
    is_bidirectional: bool,
    edge_data: i32,
}

/// The current links where they have a face at both ends, and the new ones that don't repeat them.
fn keep_links(
    current: Vec<CurrentLink>,
    generated: Vec<UserEdgeLink>,
    labels: &[Option<i32>],
    faces: &FaceGrid,
    report: &mut RegenReport,
) -> Vec<UserEdgeLink> {
    let face_at = |at: Vector3| {
        let above = at + Vector3::new(0.0, 0.3, 0.0);
        faces.under(above, 1.5, 0.5).or_else(|| faces.nearest(at, 1.5, 1.5))
    };
    let mut kept: Vec<UserEdgeLink> = Vec::new();
    for link in current {
        let (Some(from_face), Some(to_face)) = (face_at(link.from), face_at(link.to)) else {
            report.links_no_face += 1;
            continue;
        };
        if from_face == to_face {
            report.links_same_face += 1;
        } else if labels[from_face].is_none() || labels[to_face].is_none() {
            report.links_pruned += 1;
        } else {
            kept.push(UserEdgeLink {
                from_face,
                from: into_face(&faces.faces[from_face], link.from),
                to_face,
                to: into_face(&faces.faces[to_face], link.to),
                is_bidirectional: link.is_bidirectional,
                edge_data: link.edge_data,
                clearance: DEFAULT_CLEARANCE,
            });
        }
    }
    report.links_kept = kept.len();
    let pair = |link: &UserEdgeLink| [link.from_face.min(link.to_face), link.from_face.max(link.to_face)];
    let pairs: HashSet<_> = kept.iter().map(pair).collect();
    let is_near = |a: Vector3, b: Vector3| a.distance(b) < 2.0;
    let is_same = |a: &UserEdgeLink, b: &UserEdgeLink| {
        (is_near(a.from, b.from) && is_near(a.to, b.to))
            || (a.is_bidirectional && b.is_bidirectional && is_near(a.from, b.to) && is_near(a.to, b.from))
    };
    let is_new = |link: &UserEdgeLink| !pairs.contains(&pair(link)) && !kept.iter().any(|old| is_same(old, link));
    let new: Vec<_> = generated.into_iter().filter(is_new).collect();
    kept.extend(new);
    kept
}

/// A point, or if it is beside a face the nearest one that is a bit inside of it.
fn into_face(corners: &[Vector3], point: Vector3) -> Vector3 {
    if is_inside(corners, point) {
        return point;
    }
    let mut best = (Vector3::ZERO, f32::MAX);
    for [a, b] in sides(corners) {
        let along = b - a;
        let t = ((point - a).dot(along) / max(1e-9, along.length_squared())).clamp(0.0, 1.0);
        let at = a + along * t;
        let distance = at.distance_squared(point);
        if distance < best.1 {
            best = (at, distance);
        }
    }
    let centre = centre_of(corners);
    let inward = centre - best.0;
    let length = inward.length();
    if length < 1e-4 {
        centre
    } else {
        best.0 + inward * crate::nav_model::min(0.3, length * 0.5) / length
    }
}

fn centre_of(corners: &[Vector3]) -> Vector3 {
    corners.iter().fold(Vector3::ZERO, |sum, &corner| sum + corner) / corners.len() as f32
}

/// The links of the current navmeshes that can be used.
fn current_links(map: &NavigationMap, set: NavmeshSet) -> Result<Vec<CurrentLink>> {
    let mut links = Vec::new();
    for (_, entry) in map.entries_of(set) {
        let Some(mesh) = map.mesh_of(entry) else { continue };
        let to_map = entry_to_map(entry);
        let middle = |edge: &NavEdge| {
            Ok::<_, sb_io::Error>(((mesh.vertex(edge.a)? + mesh.vertex(edge.b)?) / 2.0).transform(&to_map))
        };
        let is_blocked = |edge: &NavEdge| edge.flags & edge_flags::BLOCKED != 0;
        let first = user_edges::original_edge_count(mesh).max(0) as usize;
        for (k, edge) in mesh.edges.iter().enumerate().skip(first) {
            let back = edge.opposite_edge as usize;
            let Some(back_edge) = mesh.edges.get(back).filter(|_| !is_blocked(edge) && back >> 22 == 0) else {
                continue;
            };
            let is_bidirectional = !is_blocked(back_edge);
            // Once, from its first edge
            if is_bidirectional && back < k {
                continue;
            }
            links.push(CurrentLink {
                from: middle(edge)?,
                to: middle(back_edge)?,
                is_bidirectional,
                edge_data: data_at(&mesh.edge_data, mesh.edge_data_striding, k),
            });
        }
    }
    Ok(links)
}

/// The first value of an item. 0 if it has none.
fn data_at(data: &[i32], striding: i32, item: usize) -> i32 {
    let striding = usize::try_from(striding).unwrap_or(0);
    if striding > 0 {
        data.get(item * striding).copied().unwrap_or(0)
    } else {
        0
    }
}

/// The edges of a set that are joined to other maps, in the map.
fn current_borders(map: &NavigationMap, set: NavmeshSet) -> Vec<(Vector3, Vector3)> {
    let mut by_name = HashMap::new();
    for (_, entry) in map.entries_of(set) {
        by_name.entry(entry.name_id).or_insert(entry);
    }
    let mut seen = HashSet::new();
    let mut borders = Vec::new();
    for nvc in &map.nvcs {
        let is_first = nvc.map_a() == map.map_id;
        if is_first == (nvc.map_b() == map.map_id) {
            continue;
        }
        for connector in &nvc.nvc.connectors {
            for connection in &connector.nav_mesh_connections {
                let (name_id, index) = if is_first {
                    (connector.main_name_id, connection.edge_index)
                } else {
                    (connector.target_name_id, connection.opposite_edge_index)
                };
                let entry = by_name.get(&name_id).filter(|_| seen.insert((name_id, index)));
                let ends = entry.and_then(|entry| {
                    let mesh = map.mesh_of(entry)?;
                    let edge = edge(mesh, index).ok()?;
                    let to_map = entry_to_map(entry);
                    let place = |vertex: i32| Some(mesh.vertex(vertex).ok()?.transform(&to_map));
                    Some((place(edge.a)?, place(edge.b)?))
                });
                borders.extend(ends);
            }
        }
    }
    borders
}

fn current_faces(map: &NavigationMap, set: NavmeshSet) -> Result<Vec<CurrentFace>> {
    let mut faces = Vec::new();
    for (_, entry) in map.entries_of(set) {
        let Some(mesh) = map.mesh_of(entry) else { continue };
        let to_map = entry_to_map(entry);
        for f in 0..mesh.faces.len() {
            let corners: Vec<_> = mesh.face_corners(f)?.iter().map(|corner| corner.transform(&to_map)).collect();
            if !corners.is_empty() {
                let data = data_at(&mesh.face_data, mesh.face_data_striding, f) as u32;
                faces.push(CurrentFace { centre: centre_of(&corners), corners, data, model_id: entry.model_id });
            }
        }
    }
    Ok(faces)
}

/// The faces that can be walked to from the seeds, in the order they are reached, and how many seeds are over a face.
fn reachable(
    mesh: &NavMesh,
    links: &[UserEdgeLink],
    seeds: &[Vector3],
    faces: &FaceGrid,
) -> Result<(Vec<usize>, usize)> {
    let mut linked = HashMap::<_, Vec<_>>::new();
    for link in links {
        linked.entry(link.from_face).or_default().push(link.to_face);
        if link.is_bidirectional {
            linked.entry(link.to_face).or_default().push(link.from_face);
        }
    }
    let (mut order, mut seen) = (Vec::new(), HashSet::new());
    let mut reach = |order: &mut Vec<usize>, face: usize| {
        if seen.insert(face) {
            order.push(face);
        }
    };
    let mut placed = 0;
    for &seed in seeds {
        if let Some(face) = faces.under(seed, 2.0, 0.5) {
            placed += 1;
            reach(&mut order, face);
        }
    }
    let mut at = 0;
    while let Some(&f) = order.get(at) {
        at += 1;
        for e in edges_of(&mesh.faces[f]) {
            let opposite = edge(mesh, e)?.opposite_face as usize;
            if opposite < mesh.faces.len() {
                reach(&mut order, opposite);
            }
        }
        for &face in linked.get(&f).into_iter().flatten() {
            reach(&mut order, face);
        }
    }
    Ok((order, placed))
}

/// The model that each kept face goes to, and how many have only assets under them.
fn label(
    mesh: &NavMesh,
    kept: &[usize],
    collision: &CollisionGrid,
    current: &dyn Fn(Vector3) -> Option<i32>,
) -> Result<(Vec<Option<i32>>, usize)> {
    let models = &collision.of.models;
    let mut labels = vec![None; mesh.faces.len()];
    let mut pending = Vec::new();
    for &f in kept {
        let centre = mesh.face_centre(f)?;
        let under = || {
            let below = collision.below(centre, 3.0, |_| true)?;
            // Under an asset there can be a collision further down
            models[below].or_else(|| models[collision.below(centre, 30.0, |t| models[t].is_some())?])
        };
        labels[f] = current(centre).or_else(under);
        if labels[f].is_none() {
            pending.push(f);
        }
    }
    let assets_only = pending.len();
    // The faces next to one with a label, as far as they reach
    let is_kept: HashSet<_> = kept.iter().copied().collect();
    let mut open: VecDeque<_> = kept.iter().copied().filter(|&f| labels[f].is_some()).collect();
    while let Some(f) = open.pop_front() {
        for e in edges_of(&mesh.faces[f]) {
            let opposite = edge(mesh, e)?.opposite_face as usize;
            if is_kept.contains(&opposite) && labels[opposite].is_none() {
                labels[opposite] = labels[f];
                open.push_back(opposite);
            }
        }
    }
    // Islands without one take that of the nearest face, or if none has one that of the nearest collision
    let mut labelled = Vec::new();
    for &f in kept {
        if let Some(label) = labels[f] {
            labelled.push((mesh.face_centre(f)?, label));
        }
    }
    if labelled.is_empty() {
        let triangles = collision.of.triangles.iter().zip(models).step_by(16);
        labelled = triangles.filter_map(|(&[a, b, c], &model)| Some(((a + b + c) / 3.0, model?))).collect();
    }
    for f in pending {
        if labels[f].is_none() {
            let centre = mesh.face_centre(f)?;
            let distance = |place: &(Vector3, i32)| place.0.distance_squared(centre);
            let nearest =
                labelled.iter().reduce(|best, place| if distance(place) < distance(best) { place } else { best });
            labels[f] = nearest.map(|place| place.1);
        }
    }
    Ok((labels, assets_only))
}

struct Split {
    meshes: IndexMap<i32, NavMesh>,
    /// The number of each face in its new mesh
    new_faces: Vec<usize>,
    cuts: Vec<CutEdge>,
}

/// Makes a mesh of the faces of each model.
fn split(whole: &NavMesh, labels: &[Option<i32>]) -> Result<Split> {
    let mut by_model = IndexMap::<i32, Vec<usize>>::new();
    for (f, label) in labels.iter().enumerate() {
        if let Some(label) = *label {
            by_model.entry(label).or_default().push(f);
        }
    }
    let mut new_faces = vec![0; whole.faces.len()];
    let mut new_edges = vec![0; whole.edges.len()];
    for faces in by_model.values() {
        let edges = faces.iter().flat_map(|&f| edges_of(&whole.faces[f]));
        for (new, e) in edges.enumerate() {
            edge(whole, e)?;
            new_edges[e as usize] = new;
        }
        for (new, &f) in faces.iter().enumerate() {
            new_faces[f] = new;
        }
    }

    let mut cuts = Vec::new();
    let mut meshes = IndexMap::new();
    for (&model, faces) in &by_model {
        let mut mesh = NavMesh {
            face_data_striding: 1,
            edge_data_striding: 1,
            flags: whole.flags,
            erosion_radius: whole.erosion_radius,
            user_data: whole.user_data,
            ..NavMesh::default()
        };
        let mut new_vertices = HashMap::new();
        for &f in faces {
            let face = &whole.faces[f];
            mesh.faces.push(NavFace {
                start_edge_index: mesh.edges.len() as i32,
                start_user_edge_index: -1,
                num_user_edges: 0,
                ..face.clone()
            });
            mesh.face_data.push(data_at(&whole.face_data, whole.face_data_striding, f));
            for e in edges_of(face) {
                let edge = edge(whole, e)?;
                let (mut opposite_face, mut opposite_edge) = (NO_FACE, NO_FACE);
                let opposite = [edge.opposite_face, edge.opposite_edge].map(|index| index as usize);
                if let Some(other) = labels.get(opposite[0]).copied().flatten() {
                    let there = [new_faces[opposite[0]], new_edges[opposite[1]]];
                    if other == model {
                        [opposite_face, opposite_edge] = there.map(|index| index as u32);
                    } else {
                        let here = [new_faces[f], new_edges[e as usize]];
                        cuts.push([(model, here), (other, there)].map(|(m, [f, e])| (m, f as i32, e as i32)));
                    }
                }
                let mut vertex = |v: i32| -> Result<i32> {
                    whole.vertex(v)?;
                    Ok(*new_vertices.entry(v).or_insert_with(|| {
                        mesh.vertices.push(whole.vertices[v as usize]);
                        mesh.vertices.len() as i32 - 1
                    }))
                };
                let (a, b) = (vertex(edge.a)?, vertex(edge.b)?);
                mesh.edges.push(NavEdge { a, b, opposite_edge, opposite_face, ..edge.clone() });
                mesh.edge_data.push(data_at(&whole.edge_data, whole.edge_data_striding, e as usize));
            }
        }
        let w = [whole.aabb.min.w, whole.aabb.max.w];
        mesh.aabb = bounds(mesh.vertices.iter().map(|vertex| vertex.xyz()), w);
        meshes.insert(model, mesh);
    }
    Ok(Split { meshes, new_faces, cuts })
}

/// What changed in a map when its navmeshes were generated anew.
#[derive(Debug, Clone, Default)]
pub struct RegenResult {
    /// The files that were replaced, new or removed. The map has the new ones already
    pub files: Vec<FileChange>,
    pub changes: RemapResult,
    pub replaced: usize,
    pub added: usize,
    pub removed: usize,
    /// The ModelIDs that couldn't be given their new navmesh
    pub skipped: Vec<i32>,
    pub connections: usize,
    pub gates: usize,
    pub node_bank_faces_kept: usize,
    pub node_bank_faces_dropped: usize,
    pub cross_map_connections: usize,
    /// Maps that aren't open and so lost their connections with this one
    pub neighbours_not_loaded: Vec<String>,
}

impl RegenResult {
    fn collect(&mut self, edit: ModelEdit) {
        for change in edit.files {
            match self.files.iter_mut().find(|known| known.name == change.name) {
                Some(known) => known.after = change.after,
                None => self.files.push(change),
            }
        }
        self.changes.nvcs_changed.extend(edit.changes.nvcs_changed);
    }

    /// Takes an edit in, unless it was refused. Returns whether it was made.
    fn take(&mut self, edit: EditResult<ModelEdit>) -> EditResult<bool> {
        match edit {
            Ok(edit) => self.collect(edit),
            Err(EditError::Refused(_)) => return Ok(false),
            Err(error) => return Err(error),
        }
        Ok(true)
    }
}

/// Puts new navmeshes into the map. `neighbours` finds the other maps that are open; without it nothing is joined to them.
/// If this fails the map stays as it was.
pub fn apply(
    map: &mut NavigationMap,
    prepared: &Prepared,
    input: &RegenInput,
    neighbours: Option<&Neighbours>,
) -> EditResult<RegenResult> {
    let mut whole = map.clone();
    let result = apply_to(&mut whole, prepared, input, neighbours)?;
    *map = whole;
    Ok(result)
}

fn apply_to(
    map: &mut NavigationMap,
    prepared: &Prepared,
    input: &RegenInput,
    neighbours: Option<&Neighbours>,
) -> EditResult<RegenResult> {
    let neighbours = neighbours.filter(|_| input.joins_neighbours);
    let mut result = RegenResult {
        changes: RemapResult { is_nva_changed: true, ..RemapResult::default() },
        ..RegenResult::default()
    };
    let bank_places = node_bank_places(map);
    disconnect(map, neighbours, &mut result);
    put_models(map, prepared, &mut result)?;
    map.replace_files(&result.files)?;
    // The new meshes are in the space of the map
    let generated: HashSet<_> = prepared.sets.iter().flat_map(|set| set.meshes.keys().copied()).collect();
    for entry in map
        .navmeshes_mut()
        .iter_mut()
        .filter(|entry| generated.contains(&entry.model_id) && !result.skipped.contains(&entry.model_id))
    {
        (entry.position, entry.rotation, entry.scale) = (Vector3::ZERO, Vector3::ZERO, Vector3::ONE);
    }

    // The connections between the models, where the mesh was cut
    for PreparedSet { set, cuts, .. } in &prepared.sets {
        let mut names = HashMap::new();
        for model in map.models() {
            if let Some(entry) = model.entry(*set) {
                names.entry(model.model_id).or_insert(map.navmeshes()[entry].name_id);
            }
        }
        let mut plan = empty_plan(map, *set);
        plan.added.extend(cuts.iter().filter_map(|cut| {
            let [a, b] = cut.map(|(model, face, edge)| {
                Some(StitchEnd { map: map.map_id.clone(), name_id: *names.get(&model)?, face, edge })
            });
            Some([a?, b?])
        }));
        result.connections += plan::apply(map, &plan, false, true).changed;
    }
    let owners = map.navmeshes().iter().enumerate().filter(|(_, entry)| entry.face_count > 0);
    let owners: Vec<_> = owners.map(|(i, _)| i).collect();
    let to_map = |_, entry: &_| entry_to_map(entry);
    result.gates = gates::rebuild(map, &owners, &to_map, gates::DEFAULT_RUN_JOIN)?.added;
    put_node_banks(map, &bank_places, input.current_face_height, &mut result)?;

    if let Some(neighbours) = neighbours {
        for &set in map.profile.sets() {
            let found = plan::plan(map, neighbours, &StitchRequest::new(set))?;
            let mut across = empty_plan(map, set);
            across.added.extend(found.added.into_iter().filter(|[a, b]| a.map != b.map));
            let applied = plan::apply(map, &across, false, true);
            result.cross_map_connections += applied.changed;
            result.changes.nvcs_changed.extend(applied.nvcs_changed);
        }
    }
    edit::recompute_face_data_index(&mut map.nva, map.profile);
    Ok(result)
}

fn empty_plan(map: &NavigationMap, set: NavmeshSet) -> StitchPlan {
    StitchPlan {
        map_id: map.map_id.clone(),
        set,
        checked: 0,
        broken: Vec::new(),
        added: Vec::new(),
        missing_reverse: 0,
        neighbours: Vec::new(),
        new_nvcs: Vec::new(),
    }
}

/// Where the faces of each node bank are, or `None` for one that isn't there.
fn node_bank_places(map: &NavigationMap) -> Vec<Vec<Option<Vector3>>> {
    let place = |face: &NodeBankFace| {
        let entry = &map.navmeshes()[map.find_navmesh(face.collision_id)?];
        let centre = map.mesh_of(entry)?.face_centre(usize::try_from(face.face_index).ok()?).ok()?;
        Some(centre.transform(&entry_to_map(entry)))
    };
    map.node_banks().iter().map(|bank| bank.faces.iter().map(place).collect()).collect()
}

/// Takes out every connection and gate of the map's navmeshes.
fn disconnect(map: &mut NavigationMap, neighbours: Option<&Neighbours>, result: &mut RegenResult) {
    let names: HashSet<_> = map.navmeshes().iter().map(|entry| entry.name_id).collect();
    if let Some(connectors) = &mut map.nva.connectors {
        connectors.entries.clear();
    }
    for (i, nvc) in map.nvcs.iter_mut().enumerate() {
        let (is_first, is_second) = (nvc.map_a() == map.map_id, nvc.map_b() == map.map_id);
        let before = nvc.nvc.connectors.len();
        nvc.nvc.connectors.retain(|connector| {
            !(is_first && names.contains(&connector.main_name_id)
                || is_second && names.contains(&connector.target_name_id))
        });
        if nvc.nvc.connectors.len() == before {
            continue;
        }
        result.changes.nvcs_changed.insert(i);
        let other = nvc.opposite(&map.map_id);
        let is_loaded = neighbours.is_some_and(|neighbours| neighbours(other).is_some());
        if other != map.map_id && !is_loaded && !result.neighbours_not_loaded.iter().any(|known| known == other) {
            result.neighbours_not_loaded.push(other.to_owned());
        }
    }
    for entry in map.navmeshes_mut() {
        entry.gate_nodes.clear();
    }
}

/// The files of a model for both sets. The second is there only if the map has one.
type Documents = (Arc<HavokDocument>, Option<Arc<HavokDocument>>);

/// Gives the models their new files, removes those that have no face any more, and adds new ones.
fn put_models(map: &mut NavigationMap, prepared: &Prepared, result: &mut RegenResult) -> EditResult<()> {
    let mut ids: Vec<_> = prepared.sets.iter().flat_map(|set| set.meshes.keys().copied()).collect();
    ids.sort_unstable();
    ids.dedup();
    // A set in which a model has no faces gets an empty file
    let template = &prepared.template;
    let document = |set: NavmeshSet, id: i32| -> Result<Option<Arc<HavokDocument>>> {
        let mesh =
            prepared.sets.iter().find(|prepared| prepared.set == set).and_then(|prepared| prepared.meshes.get(&id));
        let document = match mesh {
            Some(mesh) => file::build(template, mesh)?,
            None => Some(edit::empty_copy(template)?),
        };
        Ok(document.map(Arc::new))
    };
    let documents = |id: i32| -> Result<Option<Documents>> {
        let Some(n) = document(NavmeshSet::N, id)? else { return Ok(None) };
        let o = if prepared.sets.len() > 1 { document(NavmeshSet::O, id)? } else { None };
        Ok(Some((n, o)))
    };

    let removable = edit::removable(map);
    let slots = edit::free_slots(map);
    let models = map.models();
    for model in &models {
        let id = model.model_id;
        let is_new = ids.contains(&id);
        if is_new && !removable.contains(model) && !slots.contains(model) {
            result.skipped.push(id);
        } else if is_new {
            let is_made = match documents(id)? {
                Some((n, o)) => result.take(edit::generate(map, model, &n, o.as_ref(), None))?,
                None => false,
            };
            if is_made {
                result.replaced += 1;
            } else {
                result.skipped.push(id);
            }
        } else if removable.contains(model) && result.take(edit::remove(map, model))? {
            result.removed += 1;
        }
    }
    for id in ids.into_iter().filter(|&id| !models.iter().any(|model| model.model_id == id)) {
        let is_made = match documents(id)? {
            Some((n, o)) => result.take(edit::add(map, id, &n, o.as_ref(), None))?,
            None => false,
        };
        if is_made {
            result.added += 1;
        } else {
            result.skipped.push(id);
        }
    }
    Ok(())
}

/// Gives the node banks the new faces that are where theirs were.
fn put_node_banks(
    map: &mut NavigationMap,
    places: &[Vec<Option<Vector3>>],
    height: f32,
    result: &mut RegenResult,
) -> Result<()> {
    let (mut corners, mut names) = (Vec::new(), Vec::new());
    for (_, entry) in map.entries_of(NavmeshSet::N) {
        let Some(mesh) = map.mesh_of(entry) else { continue };
        let to_map = entry_to_map(entry);
        for f in 0..mesh.faces.len() {
            corners.push(mesh.face_corners(f)?.iter().map(|corner| corner.transform(&to_map)).collect());
            names.push(NodeBankFace { face_index: f as i32, collision_id: entry.name_id });
        }
    }
    let faces = FaceGrid::new(corners);
    for (bank, places) in entries_mut(&mut map.nva.node_banks).iter_mut().zip(places) {
        bank.faces.clear();
        for place in places {
            let Some(found) = place.and_then(|place| faces.under(place, height, height)) else {
                result.node_bank_faces_dropped += 1;
                continue;
            };
            if !bank.faces.contains(&names[found]) {
                bank.faces.push(names[found].clone());
            }
            result.node_bank_faces_kept += 1;
        }
    }
    Ok(())
}

/// The triangles of the collision by where they are.
struct CollisionGrid<'a> {
    of: &'a RegenCollision,
    cells: Cells,
}

impl<'a> CollisionGrid<'a> {
    fn new(of: &'a RegenCollision) -> Self {
        Self { of, cells: Cells::of_triangles(&of.triangles, 4.0, |_| true) }
    }

    /// The first triangle below a point, of those that a condition allows. It may be a bit above.
    fn below(&self, at: Vector3, range: f32, is_wanted: impl Fn(usize) -> bool) -> Option<usize> {
        let mut best = (None, f32::MAX);
        for &t in self.cells.at(at.x, at.z).iter().filter(|&&t| is_wanted(t)) {
            let Some(y) = height_at(self.of.triangles[t], at.x, at.z, 1e-4) else { continue };
            let drop = at.y - y;
            if drop > -0.5 && drop < range && drop < best.1 {
                best = (Some(t), drop);
            }
        }
        best.0
    }
}

/// Faces by where they are.
struct FaceGrid {
    faces: Vec<Vec<Vector3>>,
    cells: Cells,
}

impl FaceGrid {
    fn new(faces: Vec<Vec<Vector3>>) -> Self {
        let mut cells = Cells::new(4.0);
        for (f, corners) in faces.iter().enumerate() {
            cells.add(corners, f);
        }
        Self { faces, cells }
    }

    /// The nearest face over or under a point.
    fn under(&self, at: Vector3, below: f32, above: f32) -> Option<usize> {
        let mut best = (None, f32::MAX);
        for &f in self.cells.at(at.x, at.z) {
            let corners = &self.faces[f];
            if !is_inside(corners, at) {
                continue;
            }
            let distance = at.y - height_on(corners, at);
            if distance >= -above && distance <= below && distance.abs() < best.1 {
                best = (Some(f), distance.abs());
            }
        }
        best.0
    }

    /// The face nearest to a point seen from above, of those at about its height.
    fn nearest(&self, at: Vector3, range: f32, height: f32) -> Option<usize> {
        let mut best = (None, range);
        for f in self.cells.between([at.x - range, at.x + range], [at.z - range, at.z + range]) {
            let corners = &self.faces[f];
            if (mean_height(corners) - at.y).abs() > height {
                continue;
            }
            let distance = if is_inside(corners, at) { 0.0 } else { flat_distance_to(corners, at) };
            if distance < best.1 {
                best = (Some(f), distance);
            }
        }
        best.0
    }
}

fn mean_height(corners: &[Vector3]) -> f32 {
    let sum = corners.iter().fold(0.0, |sum, corner| sum + f64::from(corner.y));
    (sum / corners.len() as f64) as f32
}

fn height_on(corners: &[Vector3], at: Vector3) -> f32 {
    let triangles = corners[1..].windows(2).map(|pair| [corners[0], pair[0], pair[1]]);
    let mut heights = triangles.filter_map(|triangle| height_at(triangle, at.x, at.z, 1e-4));
    heights.next().unwrap_or_else(|| mean_height(corners))
}

/// How far a point is from the outline of a face, seen from above.
fn flat_distance_to(corners: &[Vector3], at: Vector3) -> f32 {
    let q = flat(at);
    let distances = sides(corners).map(|side| {
        let [a, b]: [Vector2; 2] = side.map(flat);
        let along = b - a;
        let t = ((q - a).dot(along) / max(1e-9, along.length_squared())).clamp(0.0, 1.0);
        q.distance(a + along * t)
    });
    distances.fold(f32::MAX, crate::nav_model::min)
}

/// Whether a point is over or under a face.
fn is_inside(corners: &[Vector3], at: Vector3) -> bool {
    let crossings = corners.iter().enumerate().filter(|&(i, b)| {
        let a = corners[(i + corners.len() - 1) % corners.len()];
        (b.z > at.z) != (a.z > at.z) && at.x < (a.x - b.x) * (at.z - b.z) / (a.z - b.z) + b.x
    });
    crossings.count() % 2 == 1
}
