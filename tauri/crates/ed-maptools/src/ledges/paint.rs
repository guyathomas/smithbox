//! A drag can cross several collision parts, also several instances of one model.
//! Keep the preview separate from the bank until release and commit one history step.
use super::*;
use indexmap::IndexMap;
use sb_mapfiles::wall::CellType;
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct Stroke {
    files: IndexMap<(DocId, String), Pending>,
    seen: HashSet<(DocId, String, u32)>,
    touched: HashSet<u32>,
    pub(super) faces: Vec<[Vector3; 3]>,
}
struct Pending {
    source: Collision,
    marks: sekiro::Marks,
}

pub(super) fn set(marks: &mut sekiro::Marks, model: &str, key: u32, mode: Mode) -> Result<()> {
    match mode {
        Mode::Wall | Mode::NotWall => {
            let kind = if mode == Mode::Wall { CellType::Wall } else { CellType::None };
            marks.set_triangle(key, Some(sekiro::triangle(model, key, kind)?));
        }
        Mode::Remove => marks.set_triangle(key, None),
        Mode::NoJump | Mode::AllowJump => marks.set_no_jump(key, mode == Mode::NoJump),
        _ => return Err(invalid()),
    }
    Ok(())
}

impl Stroke {
    pub(super) fn touches(&self, id: u32) -> bool {
        self.touched.contains(&id)
    }
    pub(super) fn marks(&self, c: &Collision) -> Option<&sekiro::Marks> {
        self.files.get(&(c.map, c.model[1..].to_owned())).map(|item| &item.marks)
    }
    pub(super) fn dirty(&self) -> bool {
        !self.files.is_empty()
    }

    pub(super) fn paint(&mut self, c: &Collision, key: u32, mode: Mode) -> Result<bool> {
        let face = c.geometry.as_ref().and_then(|g| g.triangle(key)).ok_or_else(stale)?;
        let model = c.model[1..].to_owned();
        if !self.seen.insert((c.map, model.clone(), key)) {
            return Ok(false);
        }
        self.touched.insert(c.id);
        let pending = self.files.entry((c.map, model)).or_insert_with(|| Pending {
            source: c.clone(),
            marks: sekiro::Marks {
                triangles: c.wall.as_ref().map(|w| w.triangles.clone()).unwrap_or_default(),
                no_jump: c.no_jump.as_ref().map(|w| w.shape_keys.clone()).unwrap_or_default(),
            },
        });
        set(&mut pending.marks, &c.model, key, mode)?;
        self.faces.push(face.map(|v| v.transform(&c.world)));
        Ok(true)
    }

    pub(super) fn commit(self, p: &mut Project, view: u32) -> Result<()> {
        if !self.dirty() {
            return Ok(());
        }
        p.take_back()?;
        for pending in self.files.values() {
            let c = &pending.source;
            if !c.visible || !c.current(p)? || !same(&c.geometry, &scene::walls::geometry(p, view, c.id)) {
                return Err(stale());
            }
        }
        let description = Description::new("Paint collision walls");
        p.group(ed_map::session::history(view), description.clone(), |p| {
            for Pending { source, marks } in self.files.into_values() {
                marks.replace(p, source.map, &source.model, description.clone())?;
            }
            Ok(())
        })?;
        Ok(())
    }
}
