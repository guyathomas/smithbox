//! Paint on immutable snapshots outside the project lock. A stroke replaces only
//! the images it touched, even when a flood crosses several large MSB tiles.
use super::bank::{Bank, Revision, HISTORY};
use super::tile::{Key, Layer, Slot};
use sb_contract::{Action, AppError, ChangedIds, Changes, Description, Project, Result, TaskContext};
use sb_edit::Edit;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
};
use ts_rs::TS;

#[derive(Deserialize, TS)]
pub(super) struct Stroke {
    revision: Revision,
    area: u8,
    layer: Layer,
    value: u8,
    tool: Mode,
}

#[derive(Deserialize, TS)]
enum Mode {
    Brush { size: u8, points: Vec<[f32; 2]> },
    Fill { x: i32, y: i32 },
}

type Images = BTreeMap<Key, Slot>;

struct Painter {
    images: Images,
    area: u8,
    layer: Layer,
    value: u8,
    count: u32,
}

impl Painter {
    fn value(&self, x: i32, y: i32) -> Option<u8> {
        let (key, px, py) = Key::split(self.area, x, y);
        Some(self.images.get(&key)?[self.layer.index(px, py)])
    }

    fn set(&mut self, x: i32, y: i32) {
        let (key, px, py) = Key::split(self.area, x, y);
        if let Some(image) = self.images.get_mut(&key) {
            let i = self.layer.index(px, py);
            if image[i] != self.value {
                Arc::make_mut(image)[i] = self.value;
                self.count += 1;
            }
        }
    }

    fn disc(&mut self, cx: f32, cy: f32, r: f32) {
        for y in (cy - r).floor() as i32..=(cy + r).ceil() as i32 {
            for x in (cx - r).floor() as i32..=(cx + r).ceil() as i32 {
                let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                if dx * dx + dy * dy <= r * r {
                    self.set(x, y)
                }
            }
        }
    }

    fn brush(&mut self, size: u8, points: &[[f32; 2]], check: impl Fn() -> Result<()>) -> Result<()> {
        if !(1..=64).contains(&size)
            || points.is_empty()
            || points.len() > 65536
            || points.iter().flatten().any(|v| !v.is_finite() || v.abs() > 32768.0)
        {
            return Err(AppError::invalid("Invalid map information stroke"));
        }
        let radius = size as f32 * 0.5;
        // Limit work before painting. The area visited by one sample is at most
        // (diameter + 2)^2. A handful of widely separated points can describe
        // much more work than thousands of nearby pointer events.
        let mut remaining = (64 * 1024 * 1024) / (size as i32 + 2).pow(2) - 1;
        let mut segments = Vec::new();
        for segment in points.windows(2) {
            let [x, y] = segment[0];
            let (dx, dy) = (segment[1][0] - x, segment[1][1] - y);
            let steps = (((dx * dx + dy * dy).sqrt() / (radius * 0.5).max(0.5)).ceil() as i32).max(1);
            // As in PaintLine, include both endpoints (including the rounded end
            // of the previous segment). Skip only identical endpoints.
            if dx == 0.0 && dy == 0.0 {
                continue;
            }
            remaining -= steps + 1;
            if remaining < 0 {
                return Err(AppError::invalid("The stroke is too long. Paint it in smaller sections."));
            }
            segments.push((x, y, dx, dy, steps));
        }
        self.disc(points[0][0], points[0][1], radius);
        for (x, y, dx, dy, steps) in segments {
            for i in 0..=steps {
                if i % 128 == 0 {
                    check()?
                }
                let t = i as f32 / steps as f32;
                self.disc(x + dx * t, y + dy * t, radius);
            }
        }
        Ok(())
    }

    fn fill(&mut self, x: i32, y: i32, check: impl Fn() -> Result<()>) -> Result<()> {
        let Some(target) = self.value(x, y) else { return Ok(()) };
        if target == self.value {
            return Ok(());
        }
        // Mark on enqueue. The new value is also the visited mask.
        self.set(x, y);
        let mut queue = VecDeque::from([(x, y)]);
        let mut done = 0;
        while let Some((x, y)) = queue.pop_front() {
            done += 1;
            if done % 4096 == 0 {
                check()?
            }
            for (gx, gy) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                if self.value(gx, gy) == Some(target) {
                    self.set(gx, gy);
                    queue.push_back((gx, gy));
                }
            }
        }
        Ok(())
    }
}

struct Replace {
    slot: usize,
    images: Images,
}

impl Action for Replace {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        let bank = project.parts.get_mut::<Bank>()?;
        let docs = self
            .images
            .keys()
            .map(|k| {
                bank.tiles
                    .get(k)
                    .filter(|e| e.images[self.slot].is_some())
                    .map(|e| e.doc)
                    .ok_or_else(|| AppError::conflict("Map information image is no longer open"))
            })
            .collect::<Result<Vec<_>>>()?;
        for (key, next) in &mut self.images {
            let current = bank.tiles.get_mut(key).unwrap().images[self.slot].as_mut().unwrap();
            std::mem::swap(current, next);
        }
        bank.advance();
        Ok(Changes { docs, ids: ChangedIds::All, reveal: None })
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.apply(project, false)
    }
    fn describe(&self) -> Description {
        Description::new("MAP_World_Paint")
    }
}

pub(super) fn paint(cx: TaskContext, args: Stroke) -> Result<u32> {
    let slot = args.layer.slot();
    let mut painter = cx.read(|project| {
        let bank = args.revision.check(project)?;
        let images = bank
            .tiles
            .iter()
            .filter(|(k, _)| k.area == args.area)
            .filter_map(|(key, e)| Some((*key, e.images[slot].clone()?)))
            .collect();
        Ok(Painter { images, area: args.area, layer: args.layer, value: args.value, count: 0 })
    })?;
    match args.tool {
        Mode::Brush { size, points } => painter.brush(size, &points, || cx.check())?,
        Mode::Fill { x, y } => painter.fill(x, y, || cx.check())?,
    }
    cx.edit(|project| {
        let bank = args.revision.check(project)?;
        painter
            .images
            .retain(|k, i| bank.tiles.get(k).and_then(|e| e.images[slot].as_ref()).is_some_and(|b| !Arc::ptr_eq(i, b)));
        if !painter.images.is_empty() {
            project.take_back()?;
            project.execute(HISTORY, Box::new(Replace { slot, images: painter.images }))?;
            project.trim_undo(HISTORY, 100)?;
        }
        Ok(painter.count)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn two() -> Painter {
        let mut images = Images::new();
        for x in [8, 9] {
            images.insert(Key { area: 60, x, y: 10 }, Arc::from(vec![0; 256 * 256 * 3]));
        }
        Painter { images, area: 60, layer: Layer::MapName, value: 3, count: 0 }
    }
    #[test]
    fn huge_segments_fail_before_changing_an_image() {
        let mut p = two();
        let points = [[2302.5, -2559.5], [-32768., -32768.], [32768., 32768.], [-32768., -32768.], [32768., 32768.]];
        assert!(p.brush(64, &points, || Ok(())).is_err());
        assert_eq!(p.count, 0);
    }
    #[test]
    fn a_fast_brush_goes_over_the_seam_without_gaps() {
        let mut p = two();
        p.brush(1, &[[2302.5, -2559.5], [2309.5, -2559.5]], || Ok(())).unwrap();
        assert_eq!(p.count, 8);
        for x in 2302..=2309 {
            assert_eq!(p.value(x, -2560), Some(3))
        }
        assert_eq!(p.value(2303, -2559), Some(0));
        p.layer = Layer::Weather;
        assert_eq!(p.value(2303, -2560), Some(0));
        assert!(p.brush(64, &[[f32::NAN, 0.]], || Ok(())).is_err());
    }
    #[test]
    fn four_connected_fill_stays_in_the_region_and_only_in_loaded_tiles() {
        let mut p = two();
        for x in 2048..2560 {
            p.set(x, -2558)
        }
        p.set(2049, -2560);
        p.set(2048, -2559);
        p.count = 0;
        p.value = 12;
        p.fill(2050, -2560, || Ok(())).unwrap();
        assert_eq!(p.count, 1021);
        assert_eq!(p.value(2048, -2560), Some(0));
        assert_eq!(p.value(2559, -2560), Some(12));
        assert_eq!(p.value(2559, -2558), Some(3));
        assert_eq!(p.value(2559, -2557), Some(0));
        p.fill(2050, -2560, || Ok(())).unwrap();
        assert_eq!(p.count, 1021);
    }
}
