//! Constrain the triangulation along each landing side, then flood-fill the enclosed patch.

use std::collections::{HashMap, HashSet, VecDeque};

use indexmap::IndexSet;
use sb_io::{Vector2, Vector3};

use super::work::{crosses, orient, pairs, xz, Location, Work, CORNER_SNAP, VERTEX_SNAP};

pub(super) struct Cut {
    pub corners: Vec<usize>,
    pub boundary: Vec<usize>,
    pub faces: Vec<usize>,
}

fn edges(path: &[usize]) -> impl Iterator<Item = (usize, usize)> + '_ {
    path.iter().copied().zip(path.iter().copied().cycle().skip(1))
}

impl Work {
    /// Follow the open segment a-b through triangles. A hole, vertex intersection or non-manifold exit stops it.
    fn crossed(&self, a: usize, b: usize) -> Option<Vec<(usize, usize)>> {
        let v = |i: usize| xz(self.vertices[i]);
        let intersects = |p, q| crosses(v(a), v(b), v(p), v(q));
        let (mut previous, first) = self.vertex_faces[a].iter().find_map(|&f| {
            let mut others = self.faces[f].into_iter().filter(|&i| i != a);
            let (u, w) = (others.next()?, others.next()?);
            intersects(u, w).then_some((f, (u, w)))
        })?;
        let mut result = vec![first];
        // A valid straight walk visits a triangle at most once.
        for _ in 0..self.faces.len() {
            let &(u, w) = result.last()?;
            let mut next = self.edge_faces(u, w).filter(|&f| f != previous);
            let f = next.next()?;
            if next.next().is_some() {
                return None;
            }
            let x = self.third(f, u, w)?;
            if x == b {
                return Some(result);
            }
            if intersects(u, x) {
                result.push((u, x))
            } else if intersects(w, x) {
                result.push((w, x))
            } else {
                return None;
            }
            previous = f;
        }
        None
    }

    fn diagonal(&self, u: usize, w: usize) -> Option<[usize; 4]> {
        let mut faces = self.edge_faces(u, w);
        let (f, g) = (faces.next()?, faces.next()?);
        if faces.next().is_some() || self.directed(f, u, w) == self.directed(g, u, w) {
            return None;
        }
        let (c, d) = (self.third(f, u, w)?, self.third(g, u, w)?);
        let p = |i: usize| xz(self.vertices[i]);
        (c != d && !self.has_edge(c, d) && crosses(p(c), p(d), p(u), p(w))).then_some([f, g, c, d])
    }

    /// Flip one intersected diagonal at a time, preferring a replacement that no longer intersects the requested line.
    pub fn recover(&mut self, a: usize, b: usize) -> bool {
        if a == b {
            return false;
        }
        let (start, end) = (xz(self.vertices[a]), xz(self.vertices[b]));
        for iteration in 0..1000 {
            if self.has_edge(a, b) {
                return true;
            }
            let Some(crossed) = self.crossed(a, b) else { return false };
            let mut choice = None;
            let mut options = Vec::new();
            for (u, w) in crossed {
                if let Some(diagonal @ [_, _, c, d]) = self.diagonal(u, w) {
                    let flip = (u, w, diagonal);
                    if [a, b].contains(&c)
                        || [a, b].contains(&d)
                        || !crosses(start, end, xz(self.vertices[c]), xz(self.vertices[d]))
                    {
                        choice = Some(flip);
                        break;
                    }
                    options.push(flip);
                }
            }
            let (u, w, [f, g, c, d]) = match choice {
                Some(flip) => flip,
                None if !options.is_empty() => options[iteration % options.len()],
                None => return false,
            };
            let (s, t) = if self.directed(f, u, w) { (u, w) } else { (w, u) };
            self.set_face(f, [c, s, d]);
            self.set_face(g, [d, t, c]);
        }
        self.has_edge(a, b)
    }

    fn projected_area(&self, f: usize) -> f32 {
        let [a, b, c] = self.points(f).map(xz);
        orient(a, b, c).abs() / 2.
    }

    pub fn inside(&self, boundary: &[usize]) -> Option<Vec<usize>> {
        let p = |i: usize| xz(self.vertices[i]);
        let mut area = 0.;
        for (a, b) in edges(boundary) {
            area += p(a).x * p(b).y - p(b).x * p(a).y
        }
        let sign = area.signum();
        area = area.abs() / 2.;
        if area < 1e-4 {
            return None;
        }
        let walls: HashSet<_> = edges(boundary).map(|(a, b)| (a.min(b), a.max(b))).collect();
        let mut seen = IndexSet::new();
        let mut queue = VecDeque::new();
        for (a, b) in edges(boundary) {
            for f in self.edge_faces(a, b) {
                let x = self.third(f, a, b)?;
                if orient(p(a), p(b), p(x)) * sign > 0. && seen.insert(f) {
                    queue.push_back(f)
                }
            }
        }
        let mut found = 0.;
        while let Some(f) = queue.pop_front() {
            found += self.projected_area(f);
            if found > area * 1.1 + 0.01 {
                return None;
            }
            for (a, b) in pairs(self.faces[f]) {
                if walls.contains(&(a.min(b), a.max(b))) {
                    continue;
                }
                for g in self.edge_faces(a, b) {
                    if seen.insert(g) {
                        queue.push_back(g)
                    }
                }
            }
        }
        (!seen.is_empty() && found > area * 0.9 - 0.01).then(|| seen.into_iter().collect())
    }

    pub fn open_path(&self, a: usize, b: usize) -> Option<Vec<usize>> {
        let mut from = HashMap::from([(a, a)]);
        let mut distance = HashMap::from([(a, 0.)]);
        let mut frontier = IndexSet::from([a]);
        for _ in 0..12 {
            if frontier.is_empty() || from.contains_key(&b) {
                break;
            }
            let mut next = IndexSet::new();
            for v in frontier {
                for &f in &self.vertex_faces[v] {
                    for w in self.faces[f] {
                        if w == v || self.edge_faces(v, w).count() != 1 {
                            continue;
                        }
                        let d = distance[&v] + self.vertices[v].distance(self.vertices[w]);
                        if distance.get(&w).is_none_or(|&known| d < known) {
                            distance.insert(w, d);
                            from.insert(w, v);
                            next.insert(w);
                        }
                    }
                }
            }
            frontier = next;
        }
        if *distance.get(&b)? > self.vertices[a].distance(self.vertices[b]) * 1.5 + 0.5 {
            return None;
        }
        let mut path = vec![b];
        let mut v = b;
        while v != a {
            v = from[&v];
            path.push(v);
        }
        path.reverse();
        Some(path)
    }

    fn ray_open_edge(&self, p: Vector3, dir: Vector2, reach: f32, tolerance: f32) -> Option<Location> {
        let start = xz(p);
        let end = start + dir * reach;
        let mut best = None;
        let mut nearest = f32::MAX;
        for f in self.active() {
            for (a, b) in pairs(self.faces[f]) {
                let (p0, p1) = (xz(self.vertices[a]), xz(self.vertices[b]));
                let d = orient(Vector2::ZERO, end - start, p1 - p0);
                if d.abs() < 1e-9 {
                    continue;
                }
                let t = orient(Vector2::ZERO, p0 - start, p1 - p0) / d;
                let s = orient(Vector2::ZERO, p0 - start, end - start) / d;
                if !(0.0..=1.).contains(&t)
                    || !(0.0..=1.).contains(&s)
                    || t >= nearest
                    || self.edge_faces(a, b).count() != 1
                {
                    continue;
                }
                let point = self.vertices[a].lerp(self.vertices[b], s);
                if (point.y - p.y).abs() > tolerance {
                    continue;
                }
                best = Some(Location { face: f, edge: Some((a, b)), point });
                nearest = t;
            }
        }
        best
    }

    pub fn edge_ahead(
        &mut self,
        from: [Vector3; 2],
        dir: Vector2,
        reach: f32,
        tolerance: f32,
    ) -> Option<(Vec<usize>, usize)> {
        if from.iter().any(|p| self.locate(xz(*p), p.y, |y| (y - p.y).abs() <= tolerance, 0.).is_some()) {
            return None;
        }
        let hit = self.ray_open_edge(from[0], dir, reach, tolerance)?;
        let mut working = self.clone();
        let a = working.insert(hit, CORNER_SNAP);
        let hit = working.ray_open_edge(from[1], dir, reach, tolerance)?;
        let b = working.insert(hit, CORNER_SNAP);
        let path = working.open_path(a, b)?;
        if path.len() < 2 || working.edge_faces(path[0], path[1]).count() != 1 {
            return None;
        }
        let floor = working.edge_faces(path[0], path[1]).next()?;
        *self = working;
        Some((path, floor))
    }

    pub fn cut(
        &mut self,
        points: &[Vector3],
        tolerance: f32,
        snap: f32,
        straight_first: bool,
        corner_snap: f32,
    ) -> Result<Cut, String> {
        let mut working = self.clone();
        let mut corners = Vec::new();
        for (i, &p) in points.iter().enumerate() {
            let location = working
                .locate(xz(p), p.y, |y| (y - p.y).abs() <= tolerance, snap)
                .ok_or_else(|| format!("corner {i} not on a floor"))?;
            corners.push(working.insert(location, corner_snap));
        }
        if corners.iter().collect::<HashSet<_>>().len() != corners.len() {
            return Err("corners merged".into());
        }
        let mut boundary = Vec::new();
        for (i, (a, b)) in edges(&corners).enumerate() {
            let mut next = working.clone();
            if next.recover(a, b) {
                working = next;
                boundary.push(a);
                continue;
            }
            let path = if straight_first && i == 0 { None } else { working.open_path(a, b) };
            let path = path.ok_or_else(|| format!("side {i} not made"))?;
            boundary.extend_from_slice(&path[..path.len() - 1]);
        }
        if boundary.iter().collect::<HashSet<_>>().len() != boundary.len() {
            return Err("sides cross".into());
        }
        let faces = working.inside(&boundary).ok_or_else(|| "inside not closed".to_owned())?;
        *self = working;
        Ok(Cut { corners, boundary, faces })
    }

    /// Clear a narrow patch at the inside edge of a landing so the strip can share that edge.
    pub fn clear_behind(&mut self, a: usize, b: usize, keep: Vector2, depth: f32) -> bool {
        let mid = (xz(self.vertices[a]) + xz(self.vertices[b])) / 2.;
        let behind = |w: &Self| {
            w.edge_faces(a, b)
                .filter(|&f| w.third(f, a, b).is_some_and(|v| (xz(w.vertices[v]) - mid).dot(keep) < 0.))
                .collect::<Vec<_>>()
        };
        let faces = behind(self);
        if faces.is_empty() {
            return true;
        }
        let back = Vector3::new(-keep.x, 0., -keep.y) * depth;
        let points = [self.vertices[a], self.vertices[b], self.vertices[b] + back, self.vertices[a] + back];
        if let Ok(cut) = self.cut(&points, 0.5, 0.1, false, VERTEX_SNAP) {
            for f in cut.faces {
                self.remove_face(f)
            }
            return behind(self).is_empty();
        }
        let area = faces.iter().map(|&f| f64::from(self.projected_area(f))).sum::<f64>() as f32;
        if area > 0.25 {
            return false;
        }
        for f in faces {
            self.remove_face(f)
        }
        true
    }
}
