//! Full mod merging handles a loose script or one decompressed ESD entry inside a binder.
use std::sync::Arc;

use sb_contract::services::full_mod_merger::{Conflict, FullModMerger, MergeInput, MergeOutput};
use sb_contract::{AppError, Result, TaskContext};
use sb_core::merge::editor::{resolve_items, Policy};
use sb_core::merge::source::parts;
use sb_io::SoulsFile;
use sb_project::project_model::{containers_game, read_options, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_settings::{Assets, Settings};

use super::{apply, engine};
use crate::esd_core::bank::{kind_of, loading::parse_model, EsdBank};
use crate::esd_core::catalog::Catalog;
use crate::esd_core::Editing;

pub struct EsdMerger;

impl FullModMerger for EsdMerger {
    fn takes(&self, path: &str) -> bool {
        parts(path).1.eq_ignore_ascii_case("esd")
    }

    fn merge_with(
        &self,
        cx: &TaskContext,
        file: MergeInput,
        resolve: &mut dyn FnMut(Conflict<'_>) -> bool,
    ) -> Result<MergeOutput> {
        let Some((first, rest)) = file.mods.split_first() else { return Err(AppError::invalid("No ESD files")) };
        let kind = kind_of(&VfsPath::new(file.path)?);
        let (game, loaded, catalog) = cx.read(|p| {
            let bank = p.parts.get::<EsdBank>().ok();
            let catalog = bank.and_then(|b| b.catalog.as_ref()?.of(kind)).cloned();
            Ok((p.parts.get::<ProjectModel>()?.descriptor.project_type, bank.is_some(), catalog))
        })?;
        let catalog =
            if loaded { catalog } else { Catalog::load(game, &Assets::path("ESD"))?.and_then(|c| c.of(kind).cloned()) }
                .map(Arc::new);
        let options = read_options(containers_game(game)?, &cx.shared().get::<Settings>());
        let mut out = MergeOutput::default();
        let base =
            file.vanilla.map(|bytes| parse_model(bytes, &options).map(Arc::new)).transpose().unwrap_or_else(|error| {
                out.notes.push(format!("Vanilla_Unreadable: {error}"));
                None
            });
        let mut mine = parse_model(first.bytes, &options)?;
        let mut changed = false;
        for source in rest {
            cx.check()?;
            let theirs = parse_model(source.bytes, &options)?;
            let compared = engine::compare(
                parts(file.path).0.to_owned(),
                base.clone(),
                Some(Arc::new(mine.clone())),
                Some(Arc::new(theirs)),
                catalog.clone(),
                Policy::FULL_MOD,
                true,
            )?;
            out.notes.extend(compared.warnings.into_iter().map(|warning| format!("{}: {warning}", source.name)));
            for (_, _, row) in &compared.items {
                for slot in &row.change.duplicate_slots {
                    out.notes.push(format!("{}: {}: Duplicate_Talk_List_Index:{slot}", source.name, row.name));
                }
            }
            let choices = resolve_items(compared.items, source.name, &mut out, resolve);
            let selected: Vec<_> = choices.into_iter().map(|change| apply::Selected { change, new_id: None }).collect();
            let mut next = mine.local_ids();
            let mut edit = Editing::new(&mut mine, &mut next);
            let report = apply::apply(&mut edit, &compared.script, &selected)?;
            changed |= report.applied > 0;
            out.notes.extend(report.warnings.into_iter().map(|warning| format!("{}: {warning}", source.name)));
        }
        out.bytes = if !changed {
            first.bytes.to_vec()
        } else if mine.dlse.is_some() {
            mine.to_dlse()?.to_bytes()?
        } else {
            mine.to_esd().to_bytes()?
        };
        Ok(out)
    }
}
