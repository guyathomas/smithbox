//! The vertex brush is a preview, not an open undo step. A stroke starts with a
//! shared snapshot. Copy only the touched files, then install the result on release.
//! Commit validates the map revision before replacing the files as one undoable edit.
mod commit;
mod gesture;

use super::{
    data::{stale, Body, Source},
    display::{point, xyz, Display, Face, Hit, Mode},
};
use sb_contract::{AppError, Result, TaskContext};
use sb_io::Vector3;
use sb_navmesh::{nav_faces, nav_model::NavmeshSet, nav_rules::vertex::VertexEdit};
use sb_viewport::Ray;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use ts_rs::TS;

pub use commit::commit;
pub use gesture::{Gesture, Hover, CURSOR};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
pub enum BrushMode {
    Raise,
    Lower,
    Drag,
    Smooth,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BrushOptions {
    pub mode: BrushMode,
    pub step: f32,
    pub radius: f32,
    pub interval: f32,
    pub strength: f32,
    pub neighbours: bool,
    pub other_set: bool,
    pub link_distance: f32,
    pub opacity: f32,
    pub snap: f32,
}

impl Default for BrushOptions {
    fn default() -> Self {
        Self {
            mode: BrushMode::Raise,
            step: 0.1,
            radius: 2.,
            interval: 0.1,
            strength: 0.25,
            neighbours: true,
            other_set: false,
            link_distance: 0.1,
            opacity: 20.,
            snap: 0.5,
        }
    }
}

impl BrushOptions {
    pub fn valid(&self) -> bool {
        let at_least = |n: f32, min: f32| n.is_finite() && n >= min;
        at_least(self.step, 0.001)
            && at_least(self.radius, 0.01)
            && at_least(self.interval, 0.01)
            && (0.01..=1.).contains(&self.strength)
            && (0.0..=100.).contains(&self.opacity)
            && at_least(self.link_distance, 0.)
            && at_least(self.snap, 0.)
    }
}

#[derive(Serialize, Deserialize, TS)]
pub struct BrushStroke {
    pub samples: Vec<Hit>,
    pub offsets: Vec<[f32; 3]>,
}

#[derive(Clone, Serialize, TS)]
pub struct Pending {
    pub name: String,
    pub moved: usize,
}

#[derive(Clone)]
struct Copy {
    name: String,
    key: String,
    edit: Arc<VertexEdit>,
    faces: usize,
    allowed: Option<Arc<HashSet<usize>>>,
    other: bool,
}

impl Copy {
    fn prepare(source: &Source, i: usize) -> Result<Option<Self>> {
        let faces = source.face_count(i);
        if faces == 0 {
            return Ok(None);
        }
        let (name, key, edit, allowed) = match &source.body {
            Body::Havok(s) => {
                let map = s.data();
                let file = map.file_of(&map.navmeshes()[i]).ok_or_else(stale)?;
                let mesh = file.mesh.as_ref().ok_or_else(stale)?;
                let edit = VertexEdit::new(mesh, source.entry_world(i))?;
                (
                    file.name.clone(),
                    file.name.to_ascii_lowercase(),
                    edit,
                    Some(Arc::new(nav_faces::face_vertices(mesh))),
                )
            }
            Body::Nvm(_, m) => {
                let name = m.rooms[i].file.clone().ok_or_else(stale)?;
                let edit = m.vertex_edit(i).ok_or_else(stale)?;
                let key = name.to_ascii_lowercase();
                (name, key, edit, None)
            }
            Body::Ngp(_, m) => {
                let edit = m.vertex_edit(i).ok_or_else(stale)?;
                (m.label(i), i.to_string(), edit, None)
            }
        };
        let other = matches!(source.body, Body::Havok(_)) && source.in_set(i, NavmeshSet::O);
        Ok(Some(Self { name, key, edit: Arc::new(edit), faces, allowed, other }))
    }
    /// Only positions are staged. Flags and links may change independently. Never
    /// carry indices into different geometry after replacing a file or undoing.
    fn rebase(&mut self, old: &Self) {
        if self.faces == old.faces
            && self.edit.original() == old.edit.original()
            && (0..self.faces).all(|f| self.edit.face_corners(f) == old.edit.face_corners(f))
        {
            let world = self.edit.world();
            self.edit = old.edit.clone();
            if world != self.edit.world() {
                Arc::make_mut(&mut self.edit).set_world(world);
            }
        }
    }
}

#[derive(Clone, Default)]
pub struct Work {
    copies: Vec<Option<Copy>>,
    aliases: HashMap<String, Vec<usize>>,
}

#[derive(Clone)]
struct Movement {
    entry: usize,
    weights: Vec<(usize, f32)>,
}

impl Work {
    pub fn prepare(source: &Source, previous: Option<&Work>) -> Result<Self> {
        let mut work = Self::default();
        let changed = previous.into_iter().flat_map(Self::edited).map(|(_, v)| (&v.key, v)).collect::<HashMap<_, _>>();
        for i in 0..source.entries.len() {
            let mut file = Copy::prepare(source, i)?;
            if let Some(copy) = &mut file {
                if let Some(old) = changed.get(&copy.key) {
                    copy.rebase(old);
                }
                work.aliases.entry(copy.key.clone()).or_default().push(i);
            }
            work.copies.push(file);
        }
        Ok(work)
    }
    fn iter(&self) -> impl Iterator<Item = (usize, &Copy)> {
        self.copies.iter().enumerate().filter_map(|(i, copy)| Some((i, copy.as_ref()?)))
    }
    fn edited(&self) -> impl Iterator<Item = (usize, &Copy)> {
        self.iter().filter(|(i, v)| self.aliases[&v.key][0] == *i && v.edit.is_edited())
    }
    fn get(&self, i: usize) -> Result<&Copy> {
        self.copies.get(i).and_then(Option::as_ref).ok_or_else(stale)
    }
    pub fn changed(&self, i: usize) -> Option<&VertexEdit> {
        self.copies.get(i)?.as_ref().map(|f| f.edit.as_ref()).filter(|e| e.is_edited())
    }
    pub fn pending(&self) -> Vec<Pending> {
        self.edited().map(|(_, file)| Pending { name: file.name.clone(), moved: file.edit.moved_count() }).collect()
    }
    pub fn has_edits(&self) -> bool {
        self.edited().next().is_some()
    }
    pub fn name(&self, entry: usize) -> Result<&str> {
        Ok(&self.get(entry)?.name)
    }
    fn hit(&self, source: &Source, display: &Display, ray: Ray) -> Option<Hit> {
        let direction = ray.direction.normalize();
        self.iter()
            .filter(|(i, _)| display.includes(source, *i))
            .filter_map(|(entry, file)| {
                let hit = file.edit.ray_cast(ray.origin, direction)?;
                Some((hit.distance, Hit { face: Face { entry, face: hit.face }, point: xyz(hit.point) }))
            })
            .min_by(|(a, _), (b, _)| a.total_cmp(b))
            .map(|(_, hit)| hit)
    }
    fn moves(&self, source: &Source, display: &Display, hit: Hit) -> Result<Vec<Movement>> {
        let Face { entry, face } = hit.face;
        if !display.includes(source, entry) {
            return Err(stale());
        }
        let p = point(hit.point)?;
        let file = self.get(entry)?;
        let brush = display.brush;
        let vertex = file.edit.nearest_corner(face, p).ok_or_else(stale)?;
        let mut own = file.edit.falloff(p, 0., brush.radius);
        if own.is_empty() {
            own.push((vertex, 1.));
        }
        let mut moves = vec![Movement { entry, weights: own }];
        if !(brush.neighbours || brush.other_set) {
            return Ok(moves);
        }
        let mut seen = HashSet::from([&file.key]);
        for (i, copy) in self.iter() {
            let other = file.other != copy.other;
            if (if other { !brush.other_set } else { !brush.neighbours || !display.includes(source, i) })
                || !seen.insert(&copy.key)
            {
                continue;
            }
            let inner = if other { brush.link_distance } else { 0.0 };
            let weights = copy.edit.falloff(p, inner, brush.radius);
            if !weights.is_empty() {
                moves.push(Movement { entry: i, weights });
            }
        }
        Ok(moves)
    }
    fn smooth(&mut self, moves: &[Movement], strength: f32, other: bool) -> Result<()> {
        let mut points = Vec::new();
        for movement in moves {
            let copy = self.get(movement.entry)?;
            if copy.other != other {
                continue;
            }
            for &(vertex, weight) in &movement.weights {
                points.push((copy.edit.world_vertex(vertex).ok_or_else(stale)?, weight));
            }
        }
        let Some((centre, normal)) = sb_collision::plane::fit_plane(&points) else { return Ok(()) };
        for movement in moves {
            let copy = self.get(movement.entry)?;
            if copy.other != other {
                continue;
            }
            let mut offsets = Vec::new();
            for &(vertex, weight) in &movement.weights {
                let distance = (copy.edit.world_vertex(vertex).ok_or_else(stale)? - centre).dot(normal);
                if distance.abs() >= 1e-6 {
                    offsets.push((vertex, -normal * (distance * weight * strength)));
                }
            }
            self.apply(movement.entry, |edit| edit.offset_world(&offsets))?;
        }
        Ok(())
    }
    fn apply(&mut self, entry: usize, change: impl FnOnce(&mut VertexEdit) -> sb_io::Result<()>) -> Result<()> {
        let copy = self.copies[entry].as_mut().ok_or_else(stale)?;
        let edit = Arc::make_mut(&mut copy.edit);
        change(edit)?;
        let changed = copy.edit.clone();
        for &alias in &self.aliases[&copy.key] {
            if alias == entry {
                continue;
            }
            let other = self.copies[alias].as_mut().ok_or_else(stale)?;
            let world = other.edit.world();
            other.edit = changed.clone();
            if world != other.edit.world() && !Arc::make_mut(&mut other.edit).set_world(world) {
                return Err(stale());
            }
        }
        Ok(())
    }
    fn move_by(&mut self, moves: &[Movement], delta: Vector3) -> Result<()> {
        for movement in moves {
            self.apply(movement.entry, |e| e.move_world(&movement.weights, delta))?;
        }
        Ok(())
    }
    fn sample(&mut self, brush: BrushOptions, moves: &[Movement]) -> Result<()> {
        match brush.mode {
            BrushMode::Raise => self.move_by(moves, Vector3::UNIT_Y * brush.step),
            BrushMode::Lower => self.move_by(moves, -Vector3::UNIT_Y * brush.step),
            BrushMode::Smooth => {
                self.smooth(moves, brush.strength, false)?;
                self.smooth(moves, brush.strength, true)
            }
            BrushMode::Drag => Err(stale()),
        }
    }
    pub fn stroke(&mut self, cx: &TaskContext, source: &Source, display: &Display, stroke: &BrushStroke) -> Result<()> {
        let drag = display.brush.mode == BrushMode::Drag;
        if display.mode != Mode::Brush
            || !display.shown
            || stroke.samples.is_empty()
            || (drag && stroke.samples.len() != 1)
            || (!drag && !stroke.offsets.is_empty())
            || stroke.samples.len().saturating_add(stroke.offsets.len()) > 65536
        {
            return Err(AppError::invalid("Invalid navigation brush stroke"));
        }
        if drag {
            let moves = self.moves(source, display, stroke.samples[0])?;
            for &offset in &stroke.offsets {
                cx.check()?;
                let offset = point(offset)?;
                if offset.y != 0. {
                    return Err(AppError::invalid("Navigation drag must be horizontal"));
                }
                self.move_by(&moves, offset)?;
            }
        } else {
            for &hit in &stroke.samples {
                cx.check()?;
                let moves = self.moves(source, display, hit)?;
                self.sample(display.brush, &moves)?;
            }
        }
        Ok(())
    }
}
