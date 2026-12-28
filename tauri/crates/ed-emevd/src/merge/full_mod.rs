//! Only loose EMEVDs belong to the full mod merger. DCX is handled by its outer storage layer.
use sb_contract::services::full_mod_merger::{Conflict, FullModMerger, MergeInput, MergeOutput};
use sb_contract::{AppError, Result, TaskContext};
use sb_core::merge::editor::{resolve_items, Policy};
use sb_io::SoulsFile;
use sb_project::project_model::ProjectModel;
use sb_scripts::emevd::Emevd;
use sb_settings::Localization;
use std::sync::Arc;

use super::{apply, engine};
use crate::emevd_core::{loading, text_of, EmevdData};

pub struct EmevdMerger;

impl FullModMerger for EmevdMerger {
    fn takes(&self, path: &str) -> bool {
        let path = path.to_ascii_lowercase().replace('\\', "/");
        let path = path.strip_suffix(".dcx").unwrap_or(&path).trim_start_matches('/');
        path.starts_with("event/") && path.ends_with(".emevd")
    }

    fn merge_with(
        &self,
        cx: &TaskContext,
        file: MergeInput,
        resolve: &mut dyn FnMut(Conflict<'_>) -> bool,
    ) -> Result<MergeOutput> {
        let Some((first, rest)) = file.mods.split_first() else { return Err(AppError::invalid("No event files")) };
        let (game, catalog) = cx.read(|project| {
            Ok((
                project.parts.get::<ProjectModel>()?.descriptor.project_type,
                EmevdData::of(project).ok().map(|data| data.catalog.clone()),
            ))
        })?;
        let catalog = match catalog {
            Some(catalog) => catalog,
            None => Arc::new(loading::load_catalog(game, &text_of(cx.shared().get::<Localization>()))?),
        };
        let mut out = MergeOutput::default();
        let base = file.vanilla.and_then(|bytes| {
            Emevd::from_bytes(bytes)
                .map_err(|error| {
                    out.notes.push(format!("Vanilla_Unreadable: {error}"));
                })
                .ok()
        });
        let mut mine = Emevd::from_bytes(first.bytes)?;
        let mut changed = false;
        for source in rest {
            cx.check()?;
            let theirs = Emevd::from_bytes(source.bytes)?;
            let compared = engine::compare(base.as_ref(), &mine, &theirs, &catalog, Policy::FULL_MOD, true)?;
            out.notes.extend(compared.warnings.into_iter().map(|warning| format!("{}: {warning}", source.name)));
            let chosen = resolve_items(compared.items, source.name, &mut out, resolve);
            let report = apply::apply(&mut mine, &catalog, &compared.order, chosen, &Default::default())?;
            changed |= report.applied > 0;
            out.notes.extend(report.warnings.into_iter().map(|warning| format!("{}: {warning}", source.name)));
        }
        out.bytes = if changed { mine.to_bytes()? } else { first.bytes.to_vec() };
        Ok(out)
    }
}
