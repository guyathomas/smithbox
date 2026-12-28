//! Full Mod Merge passes decompressed .tae entries and handles their outer binders.
use sb_contract::services::full_mod_merger::{Conflict, FullModMerger, MergeInput, MergeOutput};
use sb_contract::{AppError, Result, TaskContext};
use sb_core::merge::editor::{resolve_items, Policy};
use sb_core::merge::source::parts;
use sb_io::SoulsFile;
use sb_scripts::tae::Tae;

use super::{apply, engine};

pub struct TaeMerger;

impl FullModMerger for TaeMerger {
    fn takes(&self, path: &str) -> bool {
        parts(path).1.eq_ignore_ascii_case("tae")
    }
    fn merge_with(
        &self,
        cx: &TaskContext,
        file: MergeInput,
        resolve: &mut dyn FnMut(Conflict<'_>) -> bool,
    ) -> Result<MergeOutput> {
        let Some((first, rest)) = file.mods.split_first() else { return Err(AppError::invalid("No time acts")) };
        let mut out = MergeOutput::default();
        let mut mine = Tae::from_bytes(first.bytes)?;
        let vanilla = file.vanilla.and_then(|data| Tae::from_bytes(data).ok()).filter(|v| engine::compatible(v, &mine));
        if file.vanilla.is_some() && vanilla.is_none() {
            out.notes.push("Vanilla_Unreadable".into())
        }
        let mut changed = false;
        for source in rest {
            cx.check()?;
            let other = Tae::from_bytes(source.bytes)?;
            let review = engine::compare(parts(file.path).0, vanilla.as_ref(), &mine, &other, Policy::FULL_MOD)?;
            if !review.problems.is_empty() {
                return Err(AppError::invalid(review.problems.join(", ")));
            }
            let chosen = resolve_items(review.rows, source.name, &mut out, resolve);
            if chosen.is_empty() {
                continue;
            }
            let mut result = mine.clone();
            let applied = apply::apply(&mut result, &mine, &other, &chosen.iter().collect::<Vec<_>>());
            changed |= applied.count > 0;
            mine = result;
        }
        out.bytes = if changed { mine.to_bytes()? } else { first.bytes.to_vec() };
        Ok(out)
    }
}
