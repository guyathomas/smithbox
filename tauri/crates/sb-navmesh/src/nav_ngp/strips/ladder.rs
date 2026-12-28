use std::collections::{BTreeMap, HashMap};

use sb_io::{Vector2, Vector3};
use sb_nav::Ngp;

use super::super::{finite, flags};
use super::work::{xz, Location, Work, CORNER_SNAP};
use super::{
    add_strip, facing, finish, min_slope, Strip, BACK_DEPTH, LADDER_ROW_HEIGHT, LADDER_WIDTH, LANDING_DEPTH,
    LANDING_SNAP, MAX_ELEMENTS,
};
use crate::nav_model::{EditError, EditResult};

fn find_floor(
    ngp: &Ngp,
    p: Vector2,
    prefer: f32,
    accept: impl Fn(f32) -> bool,
) -> EditResult<Option<(usize, Location)>> {
    let mut best = None;
    let mut inside = false;
    let mut score = f32::MAX;
    for (m, mesh) in ngp.meshes.iter().enumerate() {
        let Some(location) = Work::for_search(mesh)?.locate(p, prefer, &accept, LANDING_SNAP) else { continue };
        let in_face = location.edge.is_none();
        let distance = (location.point.y - prefer).abs() + if in_face { 0. } else { xz(location.point).distance(p) };
        if (in_face && !inside) || (in_face == inside && distance < score) {
            inside = in_face;
            score = distance;
            best = Some((m, location));
        }
    }
    Ok(best)
}

struct Ladder<'a> {
    ngp: &'a Ngp,
    home: Work,
    other: BTreeMap<usize, Work>,
    level: u32,
    result: Strip,
}

impl Ladder<'_> {
    fn landing(
        &mut self,
        floor: Option<usize>,
        base: Vector3,
        side: Vector3,
        dir: Vector3,
        label: &str,
    ) -> EditResult<([usize; 2], bool)> {
        let (i0, i1) = (base - side, base + side);
        let (o0, o1) = (i0 + dir * LANDING_DEPTH, i1 + dir * LANDING_DEPTH);
        if let Some(m) = floor {
            let local = m == self.result.mesh;
            let mut w = if local {
                self.home.clone()
            } else if let Some(work) = self.other.get(&m) {
                work.clone()
            } else {
                Work::new(&self.ngp.meshes[m])?
            };
            let before = w.clone();
            let cut = match w.cut(&[i0, i1, o1, o0], 0.75, LANDING_SNAP, true, CORNER_SNAP) {
                Err(reason) => {
                    self.result.notes.push(format!("{label}: {reason}"));
                    None
                }
                Ok(cut) if !w.clear_behind(cut.corners[0], cut.corners[1], xz(dir), BACK_DEPTH) => {
                    self.result.notes.push(format!("{label}: behind not cleared"));
                    None
                }
                Ok(cut) => Some(cut),
            };
            if let Some(cut) = cut {
                let faces =
                    w.inside(&cut.boundary).unwrap_or_else(|| cut.faces.into_iter().filter(|&f| w.live[f]).collect());
                let corners = [cut.corners[0], cut.corners[1]];
                if let Some(&f) = faces.first() {
                    self.level = w.flags[f] & flags::LEVEL
                }
                for &f in &faces {
                    w.flags[f] = flags::with_type(w.flags[f] & !flags::ATTRIBUTES, 0x18)
                }
                self.result.landing_faces += faces.len();
                if local {
                    self.home = w;
                    return Ok((corners, true));
                }
                // A ladder's landings live in its home mesh. Their boundary becomes a newly discovered gate.
                let mut moved = HashMap::new();
                let mut transfer = |home: &mut Work, source: &Work, v: usize| {
                    *moved.entry(v).or_insert_with(|| home.add_vertex(source.vertices[v]))
                };
                for f in faces {
                    let vertices = w.faces[f].map(|v| transfer(&mut self.home, &w, v));
                    self.home.add_face(vertices, w.flags[f]);
                    w.remove_face(f);
                }
                let edge = corners.map(|v| transfer(&mut self.home, &w, v));
                self.other.insert(m, w);
                return Ok((edge, true));
            }

            w = before;
            if let Some((path, f)) = w.edge_ahead([i0, i1], xz(dir), LANDING_DEPTH + LANDING_SNAP, 0.75) {
                self.level = w.flags[f] & flags::LEVEL;
                let flags = flags::with_type(self.level, 0x18);
                let forward = w.directed(f, path[0], path[1]);
                let mut down = if local {
                    path.clone()
                } else {
                    path.iter().map(|&v| self.home.add_vertex(w.vertices[v])).collect()
                };
                if local {
                    self.home = w
                } else {
                    self.other.insert(m, w);
                }
                let edge = [self.home.add_vertex(i0), self.home.add_vertex(i1)];
                let top = if forward {
                    edge
                } else {
                    down.reverse();
                    [edge[1], edge[0]]
                };
                self.result.landing_faces += add_strip(&mut self.home, top, &down, flags).len();
                self.result.notes.push(format!("{label}: bridged to the floor's edge ({} vertices)", path.len()));
                return Ok((edge, true));
            }
        }
        // The editor also permits a detached landing. The user sees the join status in the result.
        let [a, b, c, d] = [i0, i1, o1, o0].map(|v| self.home.add_vertex(v));
        let flags = flags::with_type(self.level, 0x18);
        let faces = if (i1 - i0).cross(o1 - i0).y > 0. { [[a, c, b], [a, d, c]] } else { [[a, b, c], [a, c, d]] };
        for face in faces {
            self.home.add_face(face, flags);
        }
        self.result.landing_faces += 2;
        Ok(([a, b], false))
    }
}

pub fn with_ladder(
    ngp: &Ngp,
    foot: Vector3,
    mut forward: Vector3,
    top_hint: f32,
    fallback: Option<usize>,
) -> EditResult<(Ngp, Strip)> {
    forward.y = 0.;
    if !finite(forward) || !forward.length_squared().is_finite() || forward.length_squared() < 1e-8 {
        return Err(EditError::Refused("Ladder_Facing"));
    }
    if !finite(foot) || !top_hint.is_finite() {
        return Err(EditError::Refused("Ladder_Height"));
    }
    let forward = forward.normalize();
    let side = Vector3::new(-forward.z, 0., forward.x) * (LADDER_WIDTH / 2.);
    let offset = forward * (LANDING_DEPTH / 2.);
    let bottom = find_floor(ngp, xz(foot - offset), foot.y, |y| (y - foot.y).abs() <= 1.)?;
    let low = bottom.map_or(foot.y, |(_, l)| l.point.y);
    let top = find_floor(ngp, xz(foot + offset), top_hint, |y| y > low + 1. && (y - top_hint).abs() <= 1.5)?;
    let high = top.map_or(top_hint, |(_, l)| l.point.y);
    if high < low + 1. {
        return Err(EditError::Refused("Ladder_Height"));
    }
    let lower = bottom.map(|(m, _)| m);
    let upper = top.map(|(m, _)| m);
    let home =
        lower.or(upper).or(fallback).filter(|&i| i < ngp.meshes.len()).ok_or(EditError::Refused("Ladder_No_Floor"))?;
    let mut ladder = Ladder {
        ngp,
        home: Work::new(&ngp.meshes[home])?,
        other: BTreeMap::new(),
        level: flags::DEFAULT_LEVEL,
        result: Strip { mesh: home, ..Default::default() },
    };
    let base = |y| Vector3::new(foot.x, y, foot.z);
    let (bottom, bottom_joined) = ladder.landing(lower, base(low), side, -forward, "bottom")?;
    let (top, top_joined) = ladder.landing(upper, base(high), side, forward, "top")?;
    let Ladder { mut home, mut other, level, mut result, .. } = ladder;
    result.bottom_joined = bottom_joined;
    result.top_joined = top_joined;
    result.bottom_mesh = lower.filter(|_| bottom_joined);
    result.top_mesh = upper.filter(|_| top_joined);
    result.bottom = home.vertices[bottom[0]].y;
    result.top = home.vertices[top[0]].y;
    let rows = ((result.top - result.bottom) / LADDER_ROW_HEIGHT).ceil().max(1.) as usize;
    if rows > MAX_ELEMENTS / 2 {
        return Err(EditError::Refused("Limit"));
    }
    let mut levels = vec![bottom];
    for r in 1..rows {
        let t = r as f32 / rows as f32;
        let next = [0, 1].map(|i| home.add_vertex(home.vertices[bottom[i]].lerp(home.vertices[top[i]], t)));
        levels.push(next);
    }
    levels.push(top);
    let [a, b] = bottom;
    let reverse = home.edge_faces(a, b).next().is_some_and(|f| home.directed(f, a, b));
    let flags = flags::with_type(level, 0x20);
    let mut added = Vec::new();
    for pair in levels.windows(2) {
        let ([a, b], [c, d]) = (pair[0], pair[1]);
        let faces = if reverse { [[b, a, c], [b, c, d]] } else { [[a, b, d], [a, d, c]] };
        for face in faces {
            added.push(home.add_face(face, flags))
        }
    }
    result.min_slope = min_slope(&home, &added);
    result.facing = facing(&home, &added, forward);
    result.strip_faces = added.len();
    other.insert(result.mesh, home);
    finish(ngp, other, result)
}
