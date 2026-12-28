use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use sb_mapfiles::wall::{Cell, CellType, Triangle};
use sb_mapfiles::{NoJumpWall, Wall};

/// Which triangles of the collision of a Sekiro map are walls that can be jumped off, and which can't be jumped to
/// (`WallBank`). By the models of the collision parts (`h000100`), whatever their case.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WallFiles {
    pub(super) walls: BTreeMap<String, Arc<Wall>>,
    pub(super) no_jump: BTreeMap<String, Arc<NoJumpWall>>,
}

/// What is marked on a collision.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WallMarks {
    /// By their shape keys.
    pub triangles: Vec<Triangle>,
    /// In ascending order.
    pub no_jump: Vec<u32>,
}

fn key(model: &str) -> String {
    model.to_ascii_lowercase()
}

/// The number of a collision: 100 for `h000100`.
fn number(model: &str) -> Option<i64> {
    model.get(1..)?.parse().ok()
}

impl WallFiles {
    pub fn wall(&self, model: &str) -> Option<&Arc<Wall>> {
        self.walls.get(&key(model))
    }

    pub fn no_jump_wall(&self, model: &str) -> Option<&Arc<NoJumpWall>> {
        self.no_jump.get(&key(model))
    }

    /// The mark of a triangle of the low collision.
    pub fn triangle(&self, model: &str, shape_key: u32) -> Option<&Triangle> {
        let wall = self.wall(model)?;
        let index = wall.triangles.binary_search_by_key(&shape_key, |triangle| triangle.shape_key).ok()?;
        wall.triangles.get(index)
    }

    /// Marks a triangle, or with `None` takes its mark away. A model without a file gets one, unless its name has no
    /// number.
    pub fn set_triangle(&mut self, model: &str, shape_key: u32, triangle: Option<Triangle>) {
        let mark = triangle.map(|triangle| Triangle { shape_key, ..triangle });
        let Some(wall) = self.wall_mut(model, mark.is_some()) else { return };
        let place = wall.triangles.binary_search_by_key(&shape_key, |triangle| triangle.shape_key);
        match (place, mark) {
            (Ok(index), Some(mark)) => wall.triangles[index] = mark,
            (Err(index), Some(mark)) => wall.triangles.insert(index, mark),
            (Ok(index), None) => drop(wall.triangles.remove(index)),
            (Err(_), None) => {}
        }
    }

    pub fn is_no_jump(&self, model: &str, shape_key: u32) -> bool {
        self.no_jump_wall(model).is_some_and(|file| file.shape_keys.binary_search(&shape_key).is_ok())
    }

    pub fn set_no_jump(&mut self, model: &str, shape_key: u32, is_no_jump: bool) {
        if is_no_jump == self.is_no_jump(model, shape_key) {
            return;
        }
        let keys = &mut Arc::make_mut(self.no_jump.entry(key(model)).or_insert_with(new_no_jump)).shape_keys;
        match keys.binary_search(&shape_key) {
            Ok(index) => drop(keys.remove(index)),
            Err(index) => keys.insert(index, shape_key),
        }
    }

    pub fn marks(&self, model: &str) -> WallMarks {
        WallMarks {
            triangles: self.wall(model).map(|wall| wall.triangles.clone()).unwrap_or_default(),
            no_jump: self.no_jump_wall(model).map(|file| file.shape_keys.clone()).unwrap_or_default(),
        }
    }

    /// Replaces everything that is marked on a collision, such as after its triangles got other keys.
    pub fn set_marks(&mut self, model: &str, marks: WallMarks) {
        let WallMarks { triangles, no_jump } = marks;
        if let Some(wall) = self.wall_mut(model, !triangles.is_empty()) {
            wall.triangles = triangles;
        }
        if !no_jump.is_empty() || self.no_jump_wall(model).is_some() {
            Arc::make_mut(self.no_jump.entry(key(model)).or_insert_with(new_no_jump)).shape_keys = no_jump;
        }
    }

    fn wall_mut(&mut self, model: &str, can_make: bool) -> Option<&mut Wall> {
        let key = key(model);
        if can_make && !self.walls.contains_key(&key) {
            self.walls.insert(key.clone(), Arc::new(Wall { id: number(model)?, ..Wall::default() }));
        }
        self.walls.get_mut(&key).map(Arc::make_mut)
    }
}

fn new_no_jump() -> Arc<NoJumpWall> {
    Arc::new(NoJumpWall { shape_keys: Vec::new() })
}

impl WallMarks {
    /// The marks on the triangles that are still there, by the new keys of the old ones.
    pub fn remapped(&self, new_keys: &HashMap<u32, u32>) -> Self {
        let triangle =
            |triangle: &Triangle| Some(Triangle { shape_key: *new_keys.get(&triangle.shape_key)?, ..triangle.clone() });
        let mut triangles: Vec<_> = self.triangles.iter().filter_map(triangle).collect();
        triangles.sort_by_key(|triangle| triangle.shape_key);
        let mut no_jump: Vec<_> = self.no_jump.iter().filter_map(|key| new_keys.get(key).copied()).collect();
        no_jump.sort_unstable();
        no_jump.dedup();
        Self { triangles, no_jump }
    }

    /// The mark of a whole triangle.
    pub fn triangle(model: &str, shape_key: u32, kind: CellType) -> Triangle {
        let collision_id = if kind == CellType::Wall { number(model).unwrap_or(0) } else { 0 };
        let cell = Cell { index1: 0, index2: 1, index3: 2, r#type: kind, collision_id, children: Vec::new() };
        Triangle { cell, shape_key }
    }
}
