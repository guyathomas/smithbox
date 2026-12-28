//! Smithbox.cs, TryReadFontFile. The page requests a configured slot, never a path.
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use sb_contract::{AppError, Bytes, Result, TaskContext};
use serde::Deserialize;
use ts_rs::TS;

use super::{Assets, InterfaceSettings, Settings};

#[derive(Clone, Copy, Deserialize, TS)]
#[allow(non_camel_case_types)]
pub(super) enum FontSlot {
    English_Font,
    Arabic_Font,
    Additional_Font_1,
    Additional_Font_2,
    Additional_Font_3,
    Additional_Font_4,
    Additional_Font_5,
}

impl FontSlot {
    fn path(self, settings: &InterfaceSettings) -> &str {
        match self {
            Self::English_Font => &settings.English_Font,
            Self::Arabic_Font => &settings.Arabic_Font,
            Self::Additional_Font_1 => &settings.Additional_Font_1,
            Self::Additional_Font_2 => &settings.Additional_Font_2,
            Self::Additional_Font_3 => &settings.Additional_Font_3,
            Self::Additional_Font_4 => &settings.Additional_Font_4,
            Self::Additional_Font_5 => &settings.Additional_Font_5,
        }
    }
}

fn resolve(path: &str) -> Result<PathBuf> {
    let path = path.replace('\\', "/");
    let file = Path::new(&path);
    if file.is_absolute() {
        return Ok(file.to_owned());
    }
    if !file.components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir)) {
        return Err(AppError::invalid("A relative font path must be inside the application folder"));
    }
    if let Some(asset) = path.strip_prefix("Assets/") {
        return Ok(Assets::path(asset));
    }
    Ok(std::env::current_exe()?.with_file_name(file))
}

fn read(file: &Path) -> Result<Bytes> {
    // Bound the binary response even if a selected file grows during the read.
    const LIMIT: u64 = 128 * 1024 * 1024;
    let meta = file.metadata()?;
    if !meta.is_file() || !(4..=LIMIT).contains(&meta.len()) {
        return Err(AppError::invalid("Select a font file of at most 128 MiB"));
    }
    let mut input = fs::File::open(file)?;
    let mut tag = [0; 4];
    input.read_exact(&mut tag)?;
    if !matches!(&tag, b"\0\x01\0\0" | b"true" | b"OTTO" | b"ttcf") {
        return Err(AppError::invalid("This is not a TrueType or OpenType font"));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    bytes.extend_from_slice(&tag);
    input.take(LIMIT - 3).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(AppError::invalid("The font file exceeds 128 MiB"));
    }
    Ok(Bytes(bytes))
}

pub(super) fn font(cx: TaskContext, slot: FontSlot) -> Result<Bytes> {
    let settings = cx.shared().get::<Settings>();
    let configured = slot.path(&settings.interface);
    if configured.trim().is_empty() {
        return Ok(Bytes(Vec::new()));
    }
    let file = resolve(configured)?;
    cx.check()?;
    let bytes = read(&file).inspect_err(|error| tracing::warn!("Skipped font {}: {error}", file.display()))?;
    cx.check()?;
    if configured != slot.path(&cx.shared().get::<Settings>().interface) {
        return Err(AppError::cancelled());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_font_slots_read_bundled_files_on_both_path_conventions() {
        let settings = InterfaceSettings::default();
        for slot in [FontSlot::English_Font, FontSlot::Arabic_Font, FontSlot::Additional_Font_1] {
            let path = slot.path(&settings);
            let file = resolve(path).unwrap();
            assert_eq!(resolve(&path.replace('/', "\\")).unwrap(), file);
            assert_eq!(resolve(file.to_str().unwrap()).unwrap(), file);
            let bytes = read(&file).unwrap().0;
            assert_eq!(bytes.len() as u64, file.metadata().unwrap().len());
        }
        assert!(FontSlot::Additional_Font_5.path(&settings).is_empty());
        assert!(resolve("Assets/Fonts/../../outside").is_err());
        assert!(read(&Assets::path("Fonts")).is_err());
        assert!(read(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))).is_err());
    }
}
