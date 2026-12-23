//! Writes sounds to a folder: `SoundExport.cs`.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::thread;

use parking_lot::Mutex;
use sb_contract::{AppError, ErrorCode, InFile, Result, TaskContext};
use sb_io::encoding::to_lower_invariant;
use sb_settings::localization::Argument;
use sb_settings::Localization;
use sb_sound::file_stem;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::bank::Sound;
use super::decode::{Decoder, Source};
use super::files::BankKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum ExportFormat {
    /// Decoded, 16 bits for a sample, played once.
    Wav,
    /// The files as the Wwise games have them.
    Wem,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExportReport {
    pub folder: String,
    pub total: usize,
    pub done: usize,
    pub failed: usize,
    /// Why the first one failed, after its name.
    pub first_error: Option<String>,
}

pub(super) struct Item {
    pub name: String,
    /// Without its extension.
    pub file: String,
    pub source: Source,
}

const THREADS: usize = 4;

/// Gives each sound a name of its own in the folder. `sounds` has their places in the bank too.
pub(super) fn plan(sounds: impl Iterator<Item = (usize, Item)>) -> Vec<Item> {
    let mut used = HashSet::new();
    let mut items = Vec::new();
    for (index, mut item) in sounds {
        // Two samples can have the same name
        if !used.insert(to_lower_invariant(&item.file)) {
            item.file = format!("{}_{index}", item.file);
            if !used.insert(to_lower_invariant(&item.file)) {
                continue;
            }
        }
        items.push(item);
    }
    items
}

/// The name of a sound's file: that of the sample, or for a Wwise sound its number and the name of its source.
pub fn file_name(sound: &Sound, index: usize, kind: BankKind) -> String {
    let name = if kind == BankKind::Wwise {
        let source = sound.source_file.as_deref().filter(|file| !file.is_empty()).map(file_stem);
        let source = source.or(Some(sound.name.as_str())).filter(|name| !name.is_empty());
        let media = sound.media.to_string();
        source.filter(|source| *source != media).map_or(media.clone(), |source| format!("{media}_{source}"))
    } else {
        let name = if sound.name.is_empty() { format!("#{index}") } else { file_stem(&sound.name).to_owned() };
        sound.inner_file.as_ref().map_or(name.clone(), |file| format!("{}_{name}", file_stem(file)))
    };
    sanitize(&name)
}

/// Makes a name possible for a file on every system. C# allows on Linux what Windows doesn't.
pub fn sanitize(name: &str) -> String {
    let is_bad = |c: char| c < ' ' || r#""<>|:*?\/"#.contains(c);
    let name: String = name.chars().map(|c| if is_bad(c) { '_' } else { c }).collect();
    let name = name.trim().trim_end_matches('.');
    if name.is_empty() {
        "sound".to_owned()
    } else {
        name.to_owned()
    }
}

/// Writes the sounds, a few at once. One that fails doesn't stop the others.
pub(super) fn export(
    cx: &TaskContext,
    decoder: &dyn Decoder,
    label: &str,
    folder: &Path,
    format: ExportFormat,
    items: &[Item],
) -> Result<ExportReport> {
    fs::create_dir_all(folder).in_file(folder)?;
    let localization = cx.shared().get::<Localization>();
    let text = |key: &str, arguments: &[&dyn Argument]| localization.format(key, arguments);
    let (next, done, failed) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
    let first_error = Mutex::new(None);
    let work = || {
        while let Some(item) = items.get(next.fetch_add(1, Relaxed)) {
            let result = match format {
                ExportFormat::Wav => write_wav(cx, decoder, item, &folder.join(format!("{}.wav", item.file))),
                ExportFormat::Wem => write_wem(item, &folder.join(format!("{}.wem", item.file))),
            };
            if cx.check().is_err() {
                return;
            }
            match result {
                Ok(()) => _ = done.fetch_add(1, Relaxed),
                Err(error) => {
                    failed.fetch_add(1, Relaxed);
                    first_error.lock().get_or_insert_with(|| format!("{}: {error}", item.name));
                }
            }
            let count = done.load(Relaxed) + failed.load(Relaxed);
            cx.message(text("SOUND_Export_Progress", &[&label, &count, &items.len()]));
            let _ = cx.progress(count, items.len());
        }
    };
    thread::scope(|scope| (0..THREADS.min(items.len())).for_each(|_| _ = scope.spawn(work)));

    let (total, done, failed) = (items.len(), done.into_inner(), failed.into_inner());
    let (folder, first_error) = (folder.display().to_string(), first_error.into_inner());
    if let Err(error) = cx.check() {
        tracing::info!("{}", text("SOUND_Export_Log_Cancelled", &[&label, &done, &total, &folder]));
        return Err(error);
    }
    if failed > 0 {
        let first = first_error.clone().unwrap_or_default();
        tracing::error!("{}", text("SOUND_Export_Log_Failed", &[&label, &done, &total, &failed, &folder, &first]));
    } else {
        tracing::info!("{}", text("SOUND_Export_Log_Done", &[&label, &done, &folder]));
    }
    Ok(ExportReport { folder, total, done, failed, first_error })
}

/// Goes to a file beside it first, so that no half of a sound stays.
fn write_wav(cx: &TaskContext, decoder: &dyn Decoder, item: &Item, path: &Path) -> Result<()> {
    // Another export may write the same sound to the same folder
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let part = path.with_extension(format!("wav.{}.part", NEXT.fetch_add(1, Relaxed)));
    let written = decode_to(cx, decoder, item, &part).and_then(|()| fs::rename(&part, path).in_file(path));
    if written.is_err() {
        // It may not be there
        let _ = fs::remove_file(&part);
    }
    written
}

fn decode_to(cx: &TaskContext, decoder: &dyn Decoder, item: &Item, path: &Path) -> Result<()> {
    let mut input = decoder.decode(&item.source)?;
    let mut output = File::create(path).in_file(path)?;
    let mut buffer = vec![0; 64 * 1024];
    let mut is_empty = true;
    loop {
        cx.check()?;
        let count = input.read(&mut buffer).map_err(|error| {
            AppError::new(ErrorCode::Io, format!("vgmstream couldn't decode {}: {error}", item.source.name))
        })?;
        if count == 0 {
            break;
        }
        is_empty = false;
        output.write_all(&buffer[..count]).in_file(path)?;
    }
    match is_empty {
        true => Err(AppError::new(ErrorCode::Io, format!("vgmstream found no sound in {}", item.source.name))),
        false => Ok(()),
    }
}

fn write_wem(item: &Item, path: &Path) -> Result<()> {
    fs::write(path, item.source.data.read()?).in_file(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_files() {
        assert_eq!(sanitize(" a/b:c?.wav. "), "a_b_c_.wav");
        assert_eq!(sanitize("..."), "sound");
        assert_eq!(sanitize(""), "sound");
    }
}
