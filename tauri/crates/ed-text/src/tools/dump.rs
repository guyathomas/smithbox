//! All texts of the project as text files (`FmgDumper.cs`).

use std::path::PathBuf;

use sb_contract::{AppError, Registry, Result, TaskContext};
use sb_settings::Localization;
use serde::Deserialize;
use ts_rs::TS;

use super::read_all;
use crate::text_core::{export_file_name, TextBanks};

pub(super) fn register(r: &mut Registry) {
    r.task("text/dump", |cx, args: DumpTexts| dump(&cx, args));
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct DumpTexts {
    /// The whole path of the folder to write to.
    pub folder: String,
}

#[cfg(windows)]
const LINE_END: &str = "\r\n";
#[cfg(not(windows))]
const LINE_END: &str = "\n";

/// Writes `<folder of the container>/<container>/<ID> - <name>.txt` with a line `<ID>;<text>` for each entry. How many files.
fn dump(cx: &TaskContext, args: DumpTexts) -> Result<usize> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("TEXT_Dumper_Header_Text_Dump"));
    let folder = PathBuf::from(args.folder);
    if !folder.is_absolute() {
        return Err(AppError::invalid("The path of the folder isn't a whole one"));
    }
    let containers = cx.read(|project| {
        let containers = project.parts.get::<TextBanks>()?.primary.containers();
        Ok(containers.iter().map(|container| container.id).collect::<Vec<_>>())
    })?;
    read_all(cx, &containers)?;
    let mut written = 0;
    for (at, id) in containers.iter().enumerate() {
        cx.progress(at, containers.len())?;
        let Some((path, fmgs)) = cx.read(|project| {
            let container = project.parts.get::<TextBanks>()?.primary.container(*id);
            Ok(container.map(|container| (container.file.path.as_str().to_owned(), container.fmgs().to_vec())))
        })?
        else {
            continue;
        };
        let place = path.trim_start_matches('/').rsplit_once('/').map_or("", |(place, _)| place);
        let name = path.rsplit('/').next().unwrap_or_default().split('.').next().unwrap_or_default();
        let folder = place.split('/').fold(folder.clone(), |folder, part| folder.join(part)).join(name);
        std::fs::create_dir_all(&folder)?;
        for fmg in &fmgs {
            let line =
                |entry: &sb_scripts::fmg::Entry| format!("{};{}", entry.id, entry.text.as_deref().unwrap_or_default());
            let lines: Vec<_> = fmg.entries().iter().map(line).collect();
            let file = export_file_name(&format!("{} - {}", fmg.fmg_id, fmg.name));
            std::fs::write(folder.join(format!("{file}.txt")), lines.join(LINE_END))?;
            written += 1;
        }
    }
    tracing::info!("{}", words.get("TEXT_Dumper_Finished_Dump"));
    Ok(written)
}
