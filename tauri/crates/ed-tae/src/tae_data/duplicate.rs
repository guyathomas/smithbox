//! The animation files that a duplicated time act takes with it, so that it has animations of its own
//! (`TimeActDuplicateAnimationFiles.cs`): a033_003000 becomes a051_003000.
//!
//! - An animation that plays its own file gets a copy of it under its new ID.
//! - One that imports another of the same category is pointed at the copy, and that file is copied too.
//! - An import from another category, such as the a000 that all share, stays.
//! - A file that the new category has already is kept.
//!
//! Only animations with the lower half of their ID are affected: those of the player, with a time act for each category. An
//! enemy's have their full ID, so a copy of its time act has the same files.

use std::collections::BTreeMap;
use std::sync::Arc;

use sb_contract::Result;
use sb_scripts::tae::{AnimMiniHeader, Tae};

use super::animation_files::AnimationFiles;
use super::rules::SourceRules;
use super::sources::PendingAnimationFile;

/// Which animation files the copy of a time act needs, by their full IDs, and what those of the copy are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MovedFiles {
    moves: BTreeMap<i64, i64>,
    /// How many imports now lead to the copy's own category.
    pub retargeted: usize,
}

/// The files to import for the copy of a time act.
#[derive(Debug, Default)]
pub struct DuplicatedFiles {
    pub files: Vec<Arc<PendingAnimationFile>>,
    /// The new category has these already.
    pub kept: usize,
    pub missing: usize,
    /// The source is a variant that plays another character's animations. Files of its own would stop that, so it gets none.
    pub is_shared_set: bool,
}

impl MovedFiles {
    /// Points the imports of a copy that isn't in the source yet at its own category.
    pub fn retarget(copy: &mut Tae, rules: SourceRules, from: i32, to: i32) -> Self {
        let size = rules.category_size();
        let (from, to) = (i64::from(from), i64::from(to));
        let mut result = Self::default();
        for animation in copy.animations.iter_mut().filter(|animation| animation.id < size) {
            let target = match &mut animation.mini_header {
                AnimMiniHeader::Standard(header) if header.imports_hkx => &mut header.import_hkx_source_anim_id,
                AnimMiniHeader::ImportOtherAnim { import_from_anim_id, .. } => import_from_anim_id,
                AnimMiniHeader::Standard(_) => {
                    result.moves.insert(from * size + animation.id, to * size + animation.id);
                    continue;
                }
            };
            let id = i64::from(*target);
            if id >= 0 && id / size == from {
                let moved = to * size + id % size;
                result.moves.insert(id, moved);
                *target = moved as i32;
                result.retargeted += 1;
            }
        }
        result
    }

    pub fn is_empty(&self) -> bool {
        self.moves.is_empty()
    }
}

/// Reads the files of the original. `files` are those of the source without shared sets.
pub fn prepare_files(moved: &MovedFiles, files: &AnimationFiles) -> Result<DuplicatedFiles> {
    let mut result = DuplicatedFiles::default();
    if moved.is_empty() {
        return Ok(result);
    }
    if files.is_of_character() && files.is_empty() {
        result.is_shared_set = true;
        return Ok(result);
    }
    for (old, new) in &moved.moves {
        if files.contains(*new) {
            result.kept += 1;
            continue;
        }
        let Some(bytes) = files.read(*old)? else {
            result.missing += 1;
            continue;
        };
        // Beside the original, so that a split anibnd still has each category's files together
        let binders = files.home_of(*old);
        result.files.push(Arc::new(PendingAnimationFile { id: *new, bytes, binders }));
    }
    Ok(result)
}
