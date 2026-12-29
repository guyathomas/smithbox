use super::{names, no_jump, number, replace, wall, Content};
use crate::session::FileKind;
use sb_contract::{AppError, Changes, Description, DocId, Project, Result};
use sb_mapfiles::{
    wall::{Cell, CellType, Triangle},
    NoJumpWall, Wall,
};
use std::{collections::HashMap, sync::Arc};

/// A triangle covered by one cell. Split cells retain their own saved points when remapped.
pub fn triangle(model: &str, key: u32, kind: CellType) -> Result<Triangle> {
    if kind == CellType::Split {
        return Err(AppError::invalid("A split wall cell needs children"));
    }
    let collision_id = if kind == CellType::Wall { id(model)? } else { 0 };
    Ok(Triangle { shape_key: key, cell: Cell { r#type: kind, collision_id, ..Default::default() } })
}

fn id(model: &str) -> Result<i64> {
    number(model)?.parse().map_err(|_| AppError::invalid("Invalid collision ID"))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub triangles: Vec<Triangle>,
    pub no_jump: Vec<u32>,
}

impl Marks {
    pub fn get(project: &Project, map: DocId, model: &str) -> Result<Self> {
        Ok(Self {
            triangles: wall(project, map, model)?.map(|v| v.triangles.clone()).unwrap_or_default(),
            no_jump: no_jump(project, map, model)?.map(|v| v.shape_keys.clone()).unwrap_or_default(),
        })
    }

    /// Insert or remove one cell. A brush can update many before calling replace once.
    pub fn set_triangle(&mut self, key: u32, triangle: Option<Triangle>) {
        let at = self.triangles.binary_search_by_key(&key, |v| v.shape_key);
        if let Some(mut value) = triangle {
            value.shape_key = key;
            match at {
                Ok(i) => self.triangles[i] = value,
                Err(i) => self.triangles.insert(i, value),
            }
        } else if let Ok(i) = at {
            self.triangles.remove(i);
        }
    }

    pub fn set_no_jump(&mut self, key: u32, marked: bool) {
        match (self.no_jump.binary_search(&key), marked) {
            (Err(i), true) => self.no_jump.insert(i, key),
            (Ok(i), false) => {
                self.no_jump.remove(i);
            }
            _ => {}
        }
    }

    /// Keys for triangles left out of the rebuilt collision are dropped.
    pub fn remap(&self, keys: &HashMap<u32, u32>) -> Self {
        let mut triangles: Vec<_> = self
            .triangles
            .iter()
            .filter_map(|t| {
                let shape_key = *keys.get(&t.shape_key)?;
                Some(Triangle { shape_key, cell: t.cell.clone() })
            })
            .collect();
        triangles.sort_by_key(|t| t.shape_key);
        let mut no_jump: Vec<_> = self.no_jump.iter().filter_map(|k| keys.get(k).copied()).collect();
        no_jump.sort_unstable();
        no_jump.dedup();
        Self { triangles, no_jump }
    }

    /// Apply both files as one undoable document. An emptied no-jump entry is removed on save.
    pub fn replace(
        mut self,
        project: &mut Project,
        map: DocId,
        model: &str,
        description: Description,
    ) -> Result<Option<Changes>> {
        let [wall_name, jump_name] = names(model)?;
        self.triangles.sort_by_key(|t| t.shape_key);
        self.no_jump.sort_unstable();
        self.no_jump.dedup();
        let current = wall(project, map, model)?;
        let walls = if current.is_some() || !self.triangles.is_empty() {
            let mut wall = match current {
                Some(v) => v.as_ref().clone(),
                None => Wall { id: id(model)?, ..Default::default() },
            };
            wall.triangles = self.triangles;
            Some(Content::Wall(Arc::new(wall)))
        } else {
            None
        };
        let no_jump =
            (!self.no_jump.is_empty()).then(|| Content::NoJump(Arc::new(NoJumpWall { shape_keys: self.no_jump })));
        replace(project, map, FileKind::Wall, [(wall_name, walls), (jump_name, no_jump)], description)
    }
}
