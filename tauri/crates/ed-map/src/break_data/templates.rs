use std::collections::HashMap;

use sb_mapfiles::{breakobj2, BreakGeom, BreakObj, BreakObj2, BreakPieces};

use super::builder::{BreakPart, LODS};

/// The break data of each model that breaks, from one of its instances in the game (`BreakTemplateLibrary`). The game's
/// files have it made for each place, so a copy is only close to what the game's makers would have. It has the right
/// number of pieces.
#[derive(Debug, Default)]
pub struct TemplateLibrary {
    objects: HashMap<String, BreakPieces>,
    objects2: HashMap<String, breakobj2::Entry>,
    assets: HashMap<i32, BreakPieces>,
    /// In how many entries of each file an asset model is.
    asset_lods: HashMap<i32, [usize; LODS]>,
    /// The layout of the first file, without its objects. New files get it.
    format: Option<BreakObj>,
}

impl TemplateLibrary {
    pub fn add_break_obj(&mut self, objects: &[BreakPart], file: BreakObj) {
        self.format.get_or_insert_with(|| BreakObj { objects: Vec::new(), ..file });
        // The file has no names. With another number of objects, nobody knows whose the data is
        if objects.len() != file.objects.len() {
            return;
        }
        for (part, pieces) in objects.iter().zip(file.objects) {
            if let Some(pieces) = pieces {
                self.objects.entry(key(&part.model)).or_insert(pieces);
            }
        }
    }

    pub fn add_break_obj2(&mut self, objects: &[BreakPart], file: BreakObj2) {
        let mut models = HashMap::new();
        for part in objects {
            models.entry(part.id as u32).or_insert(&part.model);
        }
        for entry in file.entries {
            if let Some(model) = models.get(&entry.object_instance_id) {
                self.objects2.entry(key(model)).or_insert(entry);
            }
        }
    }

    pub fn add_break_geom(&mut self, lod: usize, file: BreakGeom) {
        for entry in file.entries {
            self.asset_lods.entry(entry.model_id).or_default()[lod] += 1;
            self.assets.entry(entry.model_id).or_insert(entry.pieces);
        }
    }

    pub(super) fn object(&self, model: &str) -> Option<&BreakPieces> {
        self.objects.get(&key(model))
    }

    pub(super) fn object2(&self, model: &str) -> Option<&breakobj2::Entry> {
        self.objects2.get(&key(model))
    }

    pub(super) fn asset(&self, model: i32) -> Option<&BreakPieces> {
        self.assets.get(&model)
    }

    /// The file that has most of the game's entries of an asset model, and of several the most detailed.
    pub(super) fn asset_lod(&self, model: i32) -> usize {
        let counts = self.asset_lods.get(&model).copied().unwrap_or_default();
        (0..LODS).rev().max_by_key(|lod| counts[*lod]).unwrap_or_default()
    }

    pub(super) fn format(&self) -> BreakObj {
        self.format.clone().unwrap_or_default()
    }
}

/// Models are the same whatever their case.
fn key(model: &str) -> String {
    model.to_ascii_uppercase()
}
