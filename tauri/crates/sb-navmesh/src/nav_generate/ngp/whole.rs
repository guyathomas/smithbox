use super::super::{triangles::Faces, Polygon};
use super::{FaceGrid, Input, Report};
use crate::nav_model::compare_floats;
use indexmap::IndexMap;
use sb_io::Vector3;
use sb_nav::Ngp;
use std::collections::{HashMap, VecDeque};

pub(super) struct Whole {
    pub vertices: Vec<Vector3>,
    pub faces: Vec<[usize; 3]>,
    adjacent: Vec<Vec<usize>>,
}

impl Whole {
    pub fn new(polygons: Vec<Polygon>) -> Self {
        let Faces { points, mut faces, .. } = Faces::new(polygons);
        let mut edges = IndexMap::new();
        for (f, t) in faces.iter_mut().enumerate() {
            let [a, b, c] = t.map(|i| points[i]);
            if (b - a).cross(c - a).y > 0. {
                t.swap(1, 2)
            }
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                edges.entry((a.min(b), a.max(b))).or_insert_with(Vec::new).push(f);
            }
        }
        let mut adjacent = vec![Vec::new(); faces.len()];
        // Insertion order of the original edge list decides which model wins ties during spreading.
        for side in edges.into_values() {
            for &f in &side {
                adjacent[f].extend(side.iter().copied().filter(|&v| v != f));
            }
        }
        Self { vertices: points, faces, adjacent }
    }

    pub fn corners(&self, f: usize) -> [Vector3; 3] {
        self.faces[f].map(|i| self.vertices[i])
    }
    fn centre(&self, f: usize) -> Vector3 {
        let [a, b, c] = self.corners(f);
        (a + b + c) / 3.
    }

    pub fn reachable(&self, input: &Input, seeds: &[Vector3], report: &mut Report) -> Vec<bool> {
        let mut grid = FaceGrid::default();
        for f in 0..self.faces.len() {
            grid.add(0, f, self.corners(f))
        }
        let mut reached = vec![false; self.faces.len()];
        let mut queue = VecDeque::new();
        report.seeds = seeds.len();
        for &seed in seeds {
            let Some((_, f, _)) = grid.at(seed, 1.5, 1.) else { continue };
            report.seeds_placed += 1;
            if !reached[f] {
                reached[f] = true;
                queue.push_back(f)
            }
        }
        if input.seed_triangles.iter().any(|&flag| flag) {
            let mut grid = FaceGrid::default();
            for (i, &t) in input.triangles.as_chunks::<3>().0.iter().enumerate() {
                if input.seed_triangles[i] {
                    grid.add(0, i, t)
                }
            }
            for (f, hit) in reached.iter_mut().enumerate() {
                if !*hit && grid.at(self.centre(f), 1.5, 0.5).is_some() {
                    *hit = true;
                    queue.push_back(f);
                    report.seeded_by_collision += 1;
                }
            }
        }
        while let Some(f) = queue.pop_front() {
            for &g in &self.adjacent[f] {
                if !reached[g] {
                    reached[g] = true;
                    queue.push_back(g)
                }
            }
        }
        report.kept = reached.iter().filter(|&&b| b).count();
        reached
    }

    fn spread(&self, queue: &mut VecDeque<usize>, reached: &[bool], labels: &mut [Option<usize>]) -> usize {
        let mut count = 0;
        while let Some(f) = queue.pop_front() {
            for &g in &self.adjacent[f] {
                if reached[g] && labels[g].is_none() {
                    labels[g] = labels[f];
                    count += 1;
                    queue.push_back(g);
                }
            }
        }
        count
    }

    pub fn assign(
        &self,
        input: &Input,
        current: &Ngp,
        grid: &FaceGrid,
        reached: &[bool],
        report: &mut Report,
    ) -> Vec<Option<usize>> {
        let mut collision = FaceGrid::default();
        for (i, &t) in input.triangles.as_chunks::<3>().0.iter().enumerate() {
            if let Ok(group) = usize::try_from(input.groups[i]) {
                collision.add(group, i, t)
            }
        }
        let mut by_group = HashMap::new();
        for (m, &group) in input.mesh_groups.iter().take(current.meshes.len()).enumerate() {
            if let Ok(bit) = usize::try_from(group) {
                by_group.entry(bit).or_insert_with(Vec::new).push(m)
            }
        }
        let nearest = |meshes: &[usize], point: Vector3| {
            let dist = |i: usize| {
                let m = &current.meshes[i];
                let clamped = point.max(m.bounding_box_min).min(m.bounding_box_max);
                point.distance_squared(clamped)
            };
            meshes.iter().copied().min_by(|&a, &b| compare_floats(dist(a), dist(b)))
        };
        let mut labels = vec![None; self.faces.len()];
        let mut queue = VecDeque::new();
        for (f, &hit) in reached.iter().enumerate() {
            if !hit {
                continue;
            }
            let centre = self.centre(f);
            if let Some((m, _, _)) = grid.at(centre, 1., 1.).filter(|_| input.keep_meshes) {
                labels[f] = Some(m);
                report.by_current += 1;
            } else if let Some(meshes) = collision.at(centre, 1.5, 0.5).and_then(|(bit, _, _)| by_group.get(&bit)) {
                labels[f] = nearest(meshes, centre);
                report.by_collision += 1;
            }
            if labels[f].is_some() {
                queue.push_back(f)
            }
        }
        report.by_spread = self.spread(&mut queue, reached, &mut labels);
        let all: Vec<_> =
            current.meshes.iter().enumerate().filter_map(|(i, m)| (!m.faces.is_empty()).then_some(i)).collect();
        for (f, &hit) in reached.iter().enumerate() {
            if !hit || labels[f].is_some() {
                continue;
            }
            if let Some(m) = nearest(&all, self.centre(f)) {
                labels[f] = Some(m);
                queue.push_back(f);
                report.by_nearest += 1 + self.spread(&mut queue, reached, &mut labels);
            } else {
                report.dropped += 1
            }
        }
        labels
    }
}
