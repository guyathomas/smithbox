//! What is selected, as far as it can be shown: a texture as a picture, a text as text, and the start of anything else in
//! hexadecimal digits (`FilePreview.cs`).

use sb_assets::tpf::Platform;
use sb_containers::unwrap_dcx;
use sb_contract::{AppError, Bytes, Registry, Result, TaskContext};
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::VfsPath;
use sb_texture::dds::Texture;
use sb_texture::{get_dds_bytes, thumbnail};
use serde::Serialize;
use ts_rs::TS;

use crate::container::{file_name, read_exact, Container, Reader};
use crate::tree::FileTree;
use crate::views::{FileViews, OfView};

/// Larger files aren't read just for this: a movie or the data of a binder can take gigabytes.
const LARGEST_FILE: u64 = 32 << 20;
const TEXT_BYTES: usize = 64 << 10;
const HEX_BYTES: usize = 4 << 10;
/// Of a picture, in pixels.
const LARGEST_PICTURE: usize = 1024;

const TEXT_EXTENSIONS: [&str; 12] =
    [".txt", ".xml", ".lua", ".hks", ".json", ".csv", ".ini", ".cfg", ".log", ".md", ".emeld", ".fmgjson"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "FilePreview")]
pub enum Preview {
    /// Nothing is selected.
    Nothing,
    /// Why nothing can be shown.
    Message {
        text: String,
    },
    /// Ask `file/preview/picture` for it.
    Picture {
        about: String,
    },
    Text {
        text: String,
        language: TextLanguage,
    },
    Hex {
        text: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum TextLanguage {
    Plain,
    Lua,
    Html,
}

/// What a view has selected.
struct Selected {
    reader: Reader,
    path: VfsPath,
    size: Option<u64>,
    /// The key and the place of the entry.
    entry: Option<(String, Vec<usize>)>,
    /// The place of its TPF, unless the file is one, its number in it and its name.
    texture: Option<(Option<Vec<usize>>, usize, String)>,
}

fn selected(cx: &TaskContext, view: u32) -> Result<Option<Selected>> {
    cx.read(|project| {
        let view = project.parts.get::<FileViews>()?.get(view)?;
        let file = view.file.and_then(|id| project.parts.get::<FileTree>().ok()?.file(id));
        let (Some(file), Some(contents)) = (file, view.contents()) else { return Ok(None) };
        let place = |id: u32| contents.entry(id).map(|entry| entry.place.clone());
        let texture = view.texture.and_then(|id| contents.texture(id));
        Ok(Some(Selected {
            reader: Reader::new(project)?,
            path: file.entry.path.clone(),
            size: view.details().and_then(|details| details.size),
            entry: view.entry.and_then(|id| contents.entry(id)).map(|entry| (entry.key.clone(), entry.place.clone())),
            texture: texture.map(|texture| (texture.entry.and_then(place), texture.index, texture.name.clone())),
        }))
    })
}

impl Selected {
    fn container(&self) -> Result<Container> {
        self.reader.open(&self.path)?.ok_or_else(|| AppError::not_found("The file isn't a container any more"))
    }

    /// `None` for a file that is too large.
    fn data(&self) -> Result<Option<Vec<u8>>> {
        if let Some((_, place)) = &self.entry {
            return self.reader.entry_at(&self.container()?, place).map(Some);
        }
        if self.size.is_some_and(|size| size > LARGEST_FILE) {
            return Ok(None);
        }
        read_exact(self.reader.files.fs(), &self.path).map(Some)
    }

    /// The picture's TPF and its number in it.
    fn dds(&self, place: Option<&[usize]>, index: usize) -> Result<(std::sync::Arc<sb_assets::Tpf>, usize)> {
        let tpf = self.reader.tpf_at(&self.container()?, place)?;
        if index >= tpf.textures.len() {
            return Err(AppError::not_found("The TPF has no such texture any more"));
        }
        Ok((tpf, index))
    }
}

fn preview(cx: &TaskContext, view: u32) -> Result<Preview> {
    let Some(selected) = selected(cx, view)? else { return Ok(Preview::Nothing) };
    let words = &selected.reader.words;
    let shown = if let Some((place, index, name)) = &selected.texture {
        selected.dds(place.as_deref(), *index).map(|(tpf, index)| {
            let texture = &tpf.textures[index];
            let parts = [&**name, &*texture.format.to_string(), platform_name(tpf.platform)];
            Preview::Picture {
                about: words.format("FILE_ItemViewer_Preview_Texture_Info", &[&parts[0], &parts[1], &parts[2]]),
            }
        })
    } else {
        selected.data().and_then(|data| {
            let Some(data) = data else {
                return Ok(Preview::Message { text: words.get("FILE_ItemViewer_Preview_Too_Large").to_owned() });
            };
            let name = selected.entry.as_ref().map_or(selected.path.as_str(), |(key, _)| key);
            let (plain, _) = unwrap_dcx(&data, &selected.reader.options)?;
            Ok(of_data(&plain, name, words))
        })
    };
    cx.check()?;
    // The page has a place for this; it isn't a failure of the program
    Ok(shown.unwrap_or_else(|error| Preview::Message {
        text: words.format("FILE_ItemViewer_Preview_Failed", &[&error.message]),
    }))
}

/// The answer is the width and the height, little-endian with 32 bits, and then the pixels: red, green, blue and alpha.
fn picture(cx: &TaskContext, view: u32) -> Result<Bytes> {
    let selected = selected(cx, view)?;
    let Some((selected, (place, index, _))) = selected.as_ref().and_then(|it| Some((it, it.texture.as_ref()?))) else {
        return Err(AppError::not_found("No texture is selected any more"));
    };
    let (tpf, index) = selected.dds(place.as_deref(), *index)?;
    cx.check()?;
    let dds = get_dds_bytes(Some(&tpf), &tpf.textures[index])?;
    let image = Texture::read_dds(&dds).and_then(|texture| thumbnail(&texture, LARGEST_PICTURE)).map_err(|error| {
        let text = selected.reader.words.get("FILE_ItemViewer_Preview_Texture_Failed");
        AppError::invalid(text).with_details(format!("{error:?}"))
    })?;
    let head = [image.width() as u32, image.height() as u32].map(u32::to_le_bytes).concat();
    Ok(Bytes([&head, image.pixels()].concat()))
}

/// As `TPF.TPFPlatform` has them.
fn platform_name(platform: Platform) -> &'static str {
    match platform {
        Platform::Pc => "PC",
        Platform::Xbox360 => "Xbox360",
        Platform::Ps3 => "PS3",
        Platform::Ps4 => "PS4",
        Platform::Xbone => "Xbone",
        Platform::Ps5 => "PS5",
        Platform::NintendoSwitch2 => "NintendoSwitch2",
    }
}

fn of_data(data: &[u8], name: &str, words: &sb_settings::Localization) -> Preview {
    let name = to_lower_invariant(file_name(name));
    let name = name.strip_suffix(".dcx").unwrap_or(&name);
    if !TEXT_EXTENSIONS.iter().any(|extension| name.ends_with(extension)) && !looks_like_text(data) {
        return Preview::Hex { text: hex_dump(data, words) };
    }
    let mut text = String::from_utf8_lossy(&data[..data.len().min(TEXT_BYTES)]).into_owned();
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    if data.len() > TEXT_BYTES {
        let note = words.format("FILE_ItemViewer_Preview_Truncated", &[&(TEXT_BYTES >> 10)]);
        text.push_str(&format!("\n\n{note}"));
    }
    let language = match name.rsplit_once('.').map(|(_, extension)| extension) {
        Some("lua" | "hks") => TextLanguage::Lua,
        Some("xml" | "htm" | "html") => TextLanguage::Html,
        _ => TextLanguage::Plain,
    };
    Preview::Text { text, language }
}

fn looks_like_text(data: &[u8]) -> bool {
    let sample = &data[..data.len().min(4096)];
    if sample.is_empty() || sample.contains(&0) {
        return false;
    }
    let is_shown = |byte: &&u8| matches!(**byte, 0x20..=0x7E | b'\n' | b'\r' | b'\t' | 0x80..);
    sample.iter().filter(is_shown).count() as f64 >= sample.len() as f64 * 0.95
}

fn hex_dump(data: &[u8], words: &sb_settings::Localization) -> String {
    use std::fmt::Write;
    let shown = &data[..data.len().min(HEX_BYTES)];
    let mut text = String::new();
    for (row, bytes) in shown.chunks(16).enumerate() {
        // Writing to a text can't fail
        let _ = write!(text, "{:08X}  ", row * 16);
        for column in 0..16 {
            match bytes.get(column) {
                Some(byte) => _ = write!(text, "{byte:02X}"),
                None => text.push_str("  "),
            }
            text.push_str(if column == 7 { "  " } else { " " });
        }
        text.push(' ');
        text.extend(bytes.iter().map(|byte| if matches!(byte, 0x20..=0x7E) { *byte as char } else { '.' }));
        text.push('\n');
    }
    if data.len() > shown.len() {
        let note = words.format("FILE_ItemViewer_Preview_Hex_Truncated", &[&shown.len(), &data.len()]);
        text.push_str(&format!("\n{note}"));
    }
    text
}

pub fn register(r: &mut Registry) {
    r.task("file/preview", |cx, args: OfView| preview(&cx, args.view));
    r.task("file/preview/picture", |cx, args: OfView| picture(&cx, args.view));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_or_not() {
        assert!(looks_like_text(b"local a = 1\r\n"));
        assert!(looks_like_text("Über".as_bytes()));
        assert!(!looks_like_text(b""));
        assert!(!looks_like_text(b"abc\0def"));
        assert!(!looks_like_text(&[1; 20]));
        let words = sb_settings::Localization::default();
        let kind = |data: &[u8], name| match of_data(data, name, &words) {
            Preview::Text { language, .. } => Some(language),
            _ => None,
        };
        assert_eq!(kind(b"\0", "/a/b.LUA.dcx"), Some(TextLanguage::Lua));
        assert_eq!(kind(b"<a/>", "x.xml"), Some(TextLanguage::Html));
        assert_eq!(kind(b"hello", "x.unknown"), Some(TextLanguage::Plain));
        assert_eq!(kind(b"\0\x01", "x.flver"), None);
    }

    #[test]
    fn hexadecimal() {
        let words = sb_settings::Localization::default();
        let text = hex_dump(b"0123456789abcdef\0~", &words);
        assert_eq!(
            text,
            "00000000  30 31 32 33 34 35 36 37  38 39 61 62 63 64 65 66  0123456789abcdef\n\
             00000010  00 7E                                             .~\n"
        );
        assert_eq!(hex_dump(&[0; 5000], &words).lines().count(), 256 + 2);
    }
}
