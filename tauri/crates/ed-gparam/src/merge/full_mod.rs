//! The same comparison and actions as the review tool, on an isolated file. The caller handles DCX
//! and binder storage. Preserve the original bytes when nothing is taken.
use sb_contract::services::full_mod_merger::{Conflict, FullModMerger, MergeInput, MergeOutput};
use sb_contract::{AppError, Description, Result, TaskContext};
use sb_core::merge::editor::{resolve_items, Policy};
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_scripts::gparam::Gparam;

use super::{apply, engine};
use crate::gparam_core::files;
use crate::ui::history;

pub struct GparamMerger;

impl FullModMerger for GparamMerger {
    fn takes(&self, path: &str) -> bool {
        let name = path.to_ascii_lowercase();
        let name = name.strip_suffix(".dcx").unwrap_or(&name);
        name.ends_with(".gparam") || name.ends_with(".fltparam")
    }

    fn merge_with(
        &self,
        cx: &TaskContext,
        file: MergeInput,
        resolve: &mut dyn FnMut(Conflict<'_>) -> bool,
    ) -> Result<MergeOutput> {
        let Some((first, rest)) = file.mods.split_first() else { return Err(AppError::invalid("No GPARAM sources")) };
        let base = file.vanilla.map(Gparam::from_bytes).transpose()?;
        let mut mine = Gparam::from_bytes(first.bytes)?;
        let mut out = MergeOutput::default();
        let mut changed = false;
        for source in rest {
            cx.check()?;
            let theirs = Gparam::from_bytes(source.bytes)?;
            if theirs.version != mine.version {
                out.notes
                    .push(format!("{}: kept version {:?} (source {:?})", source.name, mine.version, theirs.version));
            }
            let items = engine::compare(base.as_ref(), &mine, &theirs, Policy::FULL_MOD);
            let chosen = resolve_items(items, source.name, &mut out, resolve);
            if chosen.is_empty() {
                continue;
            }
            let (mut project, id) = files::detached(cx, mine)?;
            let history = history(0);
            let mut stale = Vec::new();
            let (n, _) = project.group(history, Description::new(file.path), |project| {
                apply::apply(project, history, id, chosen.iter().map(|item| (file.path, item)), &mut stale)
            })?;
            if !stale.is_empty() {
                return Err(AppError::conflict("The GPARAM changed during merge"));
            }
            changed |= n > 0;
            mine = apply::doc(&project, id)?.to_gparam();
        }
        out.bytes = if changed { mine.to_bytes()? } else { first.bytes.to_vec() };
        Ok(out)
    }
}
