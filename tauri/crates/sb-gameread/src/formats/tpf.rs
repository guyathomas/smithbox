use std::borrow::Cow;
use std::collections::HashSet;

use crate::checker::without_end;
use crate::reader::GameFileReader;
use crate::text::{decimals_f64, ignoring_case};
use crate::{GameFile, GameReadReport, ReadError};

const TPF: u32 = 0x0046_5054;
const DDS: u32 = 0x2053_4444;
const DX10: u32 = 0x3031_5844;

/// A texture pack and the DDS files in it, as `GXCGTextureBuilder_TPF` reads them (141A03A20). The game takes size,
/// format and levels from each DDS header, and works out itself where the pixels are: the copies in the texture pack
/// are not used.
pub(crate) struct TpfGameReader;

impl GameFileReader for TpfGameReader {
    fn name(&self) -> &'static str {
        "TpfGameReader"
    }

    fn handles(&self, name: &str, file: GameFile) -> Result<bool, ReadError> {
        Ok(file.len() >= 4 && file.u32(0)? == TPF || without_end(name, ".tpf").is_some())
    }

    fn check(&self, _: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        // 141E980E0. Any of these makes the texture count 0
        if file.len() < 0x10 || file.u32(0)? != TPF {
            report.fatal("TPF-Header", 0, "This is not a texture pack (TPF). The game loads no textures from it.");
            return Ok(());
        }
        let count = file.u32(8)?;
        if count == 0 {
            report.notice("TPF-Empty", 8, "The texture pack holds no textures.");
            return Ok(());
        }
        check_header(file, report)?;
        if !report.issues.is_empty() {
            return Ok(());
        }

        let game = report.game;
        let mut names = HashSet::new();
        let mut at = if file.u8(0xF)? & 1 != 0 { 0x30 } else { 0x10 }; // 141E97110
        for i in 0..count {
            let (start, size, name_at) = (file.u32(at)?, file.u32(at + 4)?, i64::from(file.u32(at + 0xC)?));
            let kind = file.u8(at + 9)?;
            let mut label = if file.u8(0xE)? == 1 { file.utf16(name_at)? } else { file.ascii(name_at)? }; // 140B82DB3
            if label.is_empty() {
                label = format!("Texture {i}");
            } else if !names.insert(ignoring_case(&label)) {
                report.notice("TPF-Name", at + 0xC, format!("{label} is in the texture pack more than once."));
            }

            let mut texture =
                Texture { file, report: &mut *report, label, entry: at, kind, start: start.into(), size: size.into() };
            if let Some(formats) = game.tpf_formats {
                texture.check_listed(formats)?;
            } else if game.tpf_d3dx9 {
                texture.check_d3dx()?;
            } else if !texture.is_dds()? || texture.u32(4)? == 0 {
                // 141E9B400. The search for the next texture ends at the first one that fails (141E9717B)
                let message = format!(
                    "{} is not a DDS file (it may still be compressed). The game cannot load it, nor the {} textures \
                     after it.",
                    texture.label,
                    count - i - 1
                );
                report.fatal("TPF-Dds", at, message);
                return Ok(());
            } else {
                texture.check_dds()?;
            }
            at = next_entry(file, at)?;
        }
        Ok(())
    }
}

fn check_header(file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
    let game = report.game;
    let platform = file.u8(0xC)?;
    if platform != 0 {
        report.fatal(
            "TPF-Header",
            0xC,
            format!("The texture pack is for another platform ({platform}). The game loads no textures from it."),
        );
    }
    // DSR 140CE41B0 and DS2 924AC0 check only the platform
    if game.tpf_formats.is_some() || game.tpf_d3dx9 {
        return Ok(());
    }
    let flag = file.u8(0xD)?;
    if flag != 3 {
        report.fatal(
            "TPF-Header",
            0xD,
            format!(
                "Byte 0xD of the header is {flag}, and {} only accepts 3. It loads no textures from this pack.",
                game.name
            ),
        );
    }
    if file.u32(4)? == 0 {
        report.fatal(
            "TPF-Header",
            4,
            "The texture pack says its data takes 0 bytes. The game loads no textures from it.",
        );
    }
    Ok(())
}

/// 141E971D2: entries are 0x14 bytes plus any extra blocks.
fn next_entry(file: GameFile, entry: i64) -> Result<i64, ReadError> {
    let mut next = entry + 0x14;
    for _ in 0..file.u32(entry + 0x10)? {
        let size = file.u32(next + 4)?.wrapping_add(8);
        if size == 0 {
            break; // All that follow would be this same block
        }
        next += i64::from(size);
    }
    Ok(next)
}

/// One texture of a pack, and the report for what is wrong with it.
struct Texture<'a> {
    file: GameFile<'a>,
    report: &'a mut GameReadReport,
    label: String,
    /// Where the texture pack lists it
    entry: i64,
    /// Flat, cubemap, 3D or a list of flat ones, as the texture pack says
    kind: u8,
    /// Where its DDS file is, and how long
    start: i64,
    size: i64,
}

impl Texture<'_> {
    /// DSR 140CE4730, 140CEA1C0: size and mip levels come from the DDS file, but the format from the texture pack's own
    /// number, and the kind of texture from its type. Nothing else is looked at, not even whether it is a DDS file.
    fn check_listed(&mut self, formats: &[u8]) -> Result<(), ReadError> {
        let game = self.report.game.name;
        // 140CE48CB
        if self.is_compressed()? {
            return Ok(());
        }
        let (label, kind) = (&self.label, self.kind);
        if !self.is_dds()? {
            let message = format!(
                "{label} is not a DDS file (it may still be compressed). The game reads its size from whatever is \
                 there and cannot create it."
            );
            self.report.fatal("TPF-Dds", self.entry, message);
            return Ok(());
        }

        let number = self.file.u8(self.entry + 8)?;
        let format = formats.get(usize::from(number)).copied().map_or(0, u32::from);
        let (width, height, mips) = self.dimensions()?;
        if format == 0 {
            let message = format!(
                "{label} has the format number {number} in the texture pack, which {game} doesn't know. The texture is \
                 not created."
            );
            self.report.fatal("TPF-Format", self.entry + 8, message);
            return Ok(());
        }
        if kind > 1 {
            let message = format!(
                "{label} has the texture type {kind}. {game} only creates types 0 and 1, and uses the missing texture \
                 anyway."
            );
            self.report.fatal("TPF-Type", self.entry + 9, message);
            return Ok(());
        }
        if !self.has_size(width, height) || !self.has_mips(mips, width, height, width.max(height)) {
            return Ok(());
        }

        let is_cube = self.is_cube()?;
        if kind == 0 && is_cube {
            self.report_flat_cube();
        } else if kind == 1 && !is_cube {
            let message = format!(
                "{} is listed as a cubemap, but its DDS file is not one. The game reads six images from it.",
                self.label
            );
            self.report.wrong("TPF-Cube", self.entry + 9, message);
        }

        let flags = self.u32(0x50)?;
        let is_dx10 = flags & 4 != 0 && self.u32(0x54)? == DX10;
        let block = Block::of(format);
        // 140CEA234: three bytes to a pixel, made four
        let is_packed = flags == 0x40;
        let stored = self.format(is_dx10)?;
        let bits = self.u32(0x58)?;
        let message = if is_packed && (bits != 24 || block.bytes != 4 || block.width != 1) {
            Some(format!(
                "{} has {bits} bits to a pixel and no alpha, which the game always reads as 24-bit colour. It will be \
                 garbled.",
                self.label
            ))
        } else if !is_packed && stored != 0 && family(stored) != family(format) {
            Some(format!(
                "The texture pack gives {} the format number {number}, which stands for {}, but the DDS file holds {}. \
                 {game} goes by the number, so the texture will be garbled.",
                self.label,
                family(format),
                family(stored)
            ))
        } else {
            None
        };
        if let Some(message) = message {
            self.report.wrong("TPF-Format", self.entry + 8, message);
        }

        let pixel = if is_packed { 3 } else { block.bytes };
        let total = (0..mips).map(|m| {
            let (w, h) = (side(width, m), side(height, m));
            if block.width > 1 {
                ((w + 3) / 4) as f64 * ((h + 3) / 4) as f64 * block.bytes as f64
            } else {
                // 140CEA35C: rows are filled up to four bytes
                ((w * pixel + 3) / 4 * 4) as f64 * h as f64
            }
        });
        self.check_pixels(is_dx10, total.sum::<f64>() * if kind == 1 { 6.0 } else { 1.0 });
        Ok(())
    }

    /// DS2 9246F0 hands the DDS file to `D3DXCreateTextureFromFileInMemoryEx`, or the one for cubemaps, with the number
    /// of mip levels from the texture pack (0 for all). D3DX makes the levels that are missing, and takes the format
    /// from the file.
    fn check_d3dx(&mut self) -> Result<(), ReadError> {
        let game = self.report.game.name;
        // 924816
        if self.is_compressed()? {
            return Ok(());
        }
        let (label, kind) = (&self.label, self.kind);
        if !self.file.has(self.start, 0x80) || !self.file.has(self.start, self.size) {
            let message =
                format!("{label} (0x{:X} bytes at 0x{:X}) is outside the texture pack.", self.size, self.start);
            self.report.fatal("TPF-Pixels", self.entry, message);
            return Ok(());
        }
        let magic = self.u32(0)?;
        if magic != DDS {
            // D3DX takes PNG, BMP and JPG files too
            if magic == 0x474E_5089 || matches!(magic as u16, 0x4D42 | 0xD8FF) {
                return Ok(());
            }
            let message = format!("{label} is not a DDS file (it may still be compressed). The game cannot load it.");
            self.report.fatal("TPF-Dds", self.entry, message);
            return Ok(());
        }

        let (width, height, mips) = self.dimensions()?;
        if kind > 1 {
            let message = format!("{label} has the texture type {kind}. {game} only creates types 0 and 1.");
            self.report.fatal("TPF-Type", self.entry + 9, message);
            return Ok(());
        }
        if !self.has_size(width, height) {
            return Ok(());
        }
        if self.u32(0x50)? & 4 != 0 && self.u32(0x54)? == DX10 {
            let message = format!(
                "{} is a DDS file of the newer kind (DX10 header), as BC7 textures are. {game} uses Direct3D 9, which \
                 cannot read it. Save it as DXT1, DXT5 or uncompressed instead.",
                self.label
            );
            self.report.fatal("TPF-Format", self.start + 0x54, message);
            return Ok(());
        }

        let is_cube = self.is_cube()?;
        if kind == 0 && is_cube {
            self.report_flat_cube();
        } else if kind == 1 && !is_cube {
            let message = format!(
                "{} is listed as a cubemap, but its DDS file is not one. The game cannot create it.",
                self.label
            );
            self.report.fatal("TPF-Cube", self.entry + 9, message);
        }

        let block = Block::of(self.format(false)?);
        if block.bytes == 0 {
            return Ok(()); // D3DX knows more formats than are listed here
        }
        let total: f64 = (0..mips.min(32)).map(|m| block.level(width, height, m)).sum();
        let total = 128.0 + total * if is_cube { 6.0 } else { 1.0 };
        if total > self.size as f64 {
            let message = format!(
                "{} needs {} bytes for its size, format and mip levels, but only has {}. The game cannot create it.",
                self.label,
                decimals_f64(total, 0),
                self.size
            );
            self.report.fatal("TPF-Pixels", self.start, message);
        }
        Ok(())
    }

    fn check_dds(&mut self) -> Result<(), ReadError> {
        let is_dx10 = self.u32(0x50)? & 4 != 0 && self.u32(0x54)? == DX10;
        if is_dx10 {
            self.file.span(self.start + 0x80, 0x14)?;
        }
        let (width, height, mips) = self.dimensions()?;
        let block = Block::of(self.format(is_dx10)?);
        // 141E978FD: error 8
        if block.bytes == 0 {
            let (field, message) = if is_dx10 {
                let format = self.u32(0x80)?;
                let message = format!(
                    "{} uses DXGI format {format}, which the game does not know. The texture is not created.",
                    self.label
                );
                (0x80, message)
            } else {
                let (code, bits) = (self.u32(0x54)?, self.u32(0x58)?);
                let message = format!(
                    "{} uses a pixel format the game does not know (code 0x{code:X}, {bits} bits). The texture is not \
                     created.",
                    self.label
                );
                (0x4C, message)
            };
            self.report.fatal("TPF-Format", self.start + field, message);
            return Ok(());
        }
        if !self.has_size(width, height) {
            return Ok(());
        }

        let is_cube = self.is_cube()?;
        // 141E9C3E0
        let is_volume = if is_dx10 { self.u32(0x84)? == 4 } else { self.u32(0x70)? & 0x20_0000 != 0 };
        // 141E9BCF0
        let layers = match (is_cube, is_dx10) {
            (true, _) => 6,
            (false, true) => self.u32(0x8C)?,
            (false, false) => 1,
        };
        self.check_kind(is_cube, is_volume, layers);

        let depth = if is_volume { self.u32(0x18)? } else { 1 };
        if !self.has_mips(mips, width, height, width.max(height).max(depth)) {
            return Ok(());
        }

        // 141E9BE60, without checking against the size in the texture pack
        let total: f64 = (0..mips).map(|m| block.level(width, height, m) * side(depth, m) as f64).sum();
        self.check_pixels(is_dx10, total * f64::from(layers));
        Ok(())
    }

    /// Compares the type in the texture pack with what the DDS file holds.
    fn check_kind(&mut self, is_cube: bool, is_volume: bool, layers: u32) {
        let (label, kind, at) = (&self.label, self.kind, self.entry + 9);
        // 141A03BC3
        if kind > 3 {
            let message = format!("{label} has the texture type {kind}. The game only creates types 0 to 3.");
            self.report.fatal("TPF-Type", at, message);
        // 141E977E3, 141E97BD0
        } else if (kind == 2) != is_volume {
            let message = if is_volume {
                format!(
                    "{label} is a 3D texture, but the texture pack does not say so (type {kind}). The game only loads \
                     its first slice."
                )
            } else {
                format!("{label} is listed as a 3D texture, but its DDS file is not one.")
            };
            self.report.wrong("TPF-Type", at, message);
        // 141E979AA sets the cube flag
        } else if kind == 1 && (layers == 0 || !layers.is_multiple_of(6)) {
            let message = format!(
                "{label} is listed as a cubemap, but its DDS file has {layers} image(s) instead of 6. The game cannot \
                 create it."
            );
            self.report.fatal("TPF-Cube", at, message);
        } else if kind == 0 && is_cube {
            self.report_flat_cube();
        }
        if layers == 0 {
            let message = format!("{} says it has 0 images (DX10 array size). The game cannot create it.", self.label);
            self.report.fatal("TPF-Layers", self.start + 0x8C, message);
        }
    }

    /// A number in the header of the DDS file.
    fn u32(&self, at: i64) -> Result<u32, ReadError> {
        self.file.u32(self.start + at)
    }

    fn is_dds(&self) -> Result<bool, ReadError> {
        Ok(self.file.has(self.start, 0x80) && self.u32(0)? == DDS)
    }

    /// Whether it is compressed on its own.
    fn is_compressed(&self) -> Result<bool, ReadError> {
        Ok(self.file.u8(self.entry + 0xB)? & 2 != 0)
    }

    fn is_cube(&self) -> Result<bool, ReadError> {
        Ok(self.u32(0x70)? & 0x200 != 0)
    }

    /// Width, height and mip levels.
    fn dimensions(&self) -> Result<(u32, u32, u32), ReadError> {
        Ok((self.u32(0x10)?, self.u32(0xC)?, self.u32(0x1C)?.max(1)))
    }

    fn has_size(&mut self, width: u32, height: u32) -> bool {
        let has_size = width != 0 && height != 0;
        if !has_size {
            let message = format!("{} is {width} x {height} pixels. The game cannot create it.", self.label);
            self.report.fatal("TPF-Size", self.start + 0xC, message);
        }
        has_size
    }

    /// Whether a texture with this largest side can have so many mip levels. If so, there are no more than 32.
    fn has_mips(&mut self, mips: u32, width: u32, height: u32, largest: u32) -> bool {
        let has_mips = mips <= u32::BITS - largest.leading_zeros();
        if !has_mips {
            let message = format!(
                "{} says it has {mips} mip levels, more than a {width} x {height} texture can have. It cannot be \
                 created.",
                self.label
            );
            self.report.fatal("TPF-Mips", self.start + 0x1C, message);
        }
        has_mips
    }

    fn report_flat_cube(&mut self) {
        let message = format!(
            "{} is a cubemap, but the texture pack lists it as a flat texture. Shaders that expect a cubemap cannot \
             use it.",
            self.label
        );
        self.report.wrong("TPF-Cube", self.entry + 9, message);
    }

    /// Whether the bytes that the game reads for it are there: the headers, and this many for the pixels.
    fn check_pixels(&mut self, is_dx10: bool, pixels: f64) {
        let total = pixels + if is_dx10 { 148.0 } else { 128.0 };
        if total > (self.file.len() - self.start) as f64 {
            let message = format!(
                "{} needs {} bytes for its size, format and mip levels, but the texture pack ends before that. The \
                 game reads past the end.",
                self.label,
                decimals_f64(total, 0)
            );
            self.report.fatal("TPF-Pixels", self.start, message);
        } else if total > self.size as f64 {
            let message = format!(
                "{} needs {} bytes for its size, format and mip levels, but only has {}. The game shows data of the \
                 next texture in its smallest levels.",
                self.label, total as i64, self.size
            );
            self.report.wrong("TPF-Pixels", self.start, message);
        }
    }

    /// DXGI format number, or 0 (141E9B420).
    fn format(&self, is_dx10: bool) -> Result<u32, ReadError> {
        if is_dx10 {
            let format = self.u32(0x80)?;
            return Ok(if format <= 99 { format } else { 0 }); // 141E9B8E0
        }
        let (flags, code, bits) = (self.u32(0x50)?, self.u32(0x54)?, self.u32(0x58)?);
        let masks = [self.u32(0x5C)?, self.u32(0x60)?, self.u32(0x64)?, self.u32(0x68)?];
        Ok(if flags & 0x40 != 0 {
            match (bits, masks) {
                (32, [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000 | 0]) => 28,
                (32, [0xFF_0000, 0xFF00, 0xFF, 0]) => 88,
                (32, [0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000]) => 87,
                (32, [0x3FF, 0xF_FC00, 0x3FF0_0000, 0xC000_0000]) => 24,
                (32, [0xFFFF, 0xFFFF_0000, 0, 0]) => 35,
                (32, [0xFFFF_FFFF, 0, 0, 0]) => 41,
                (16, [0xF800, 0x7E0, 0x1F, 0]) => 85,
                (16, [0x7C00, 0x3E0, 0x1F, 0x8000 | 0]) => 86,
                _ => 0,
            }
        } else if flags & 0x2_0000 != 0 {
            match (bits, masks) {
                (8, [0xFF, 0, 0, 0]) => 61,
                (16, [0xFFFF, 0, 0, 0]) => 56,
                (16, [0xFF, 0, 0, 0xFF00]) => 49,
                _ => 0,
            }
        } else if flags & 0x8_0000 != 0 {
            if bits == 16 && masks == [0xFF, 0xFF00, 0, 0] {
                51
            } else {
                0
            }
        } else if flags & 2 != 0 {
            if bits == 8 {
                65
            } else {
                0
            }
        } else if flags & 4 != 0 {
            match (&code.to_le_bytes(), code) {
                (b"DXT1", _) => 71,
                (b"DXT3", _) => 74,
                (b"DXT5", _) => 77,
                (b"ATI1" | b"BC4U", _) => 80,
                (b"BC4S", _) => 81,
                (b"ATI2", _) => 83,
                (b"BC5S", _) => 84, // BC5U is not known
                (b"RGBG", _) => 68,
                (b"GRGB", _) => 69,
                (_, 36) => 11,
                (_, 110) => 13,
                (_, 111) => 54,
                (_, 112) => 34,
                (_, 113) => 10,
                (_, 114) => 41,
                (_, 115) => 16,
                (_, 116) => 2,
                _ => 0,
            }
        } else {
            0
        })
    }
}

/// A side of a mip level, which is one of 32.
fn side(length: u32, level: u32) -> i64 {
    (length >> level).max(1).into()
}

/// What a format stores together: bytes, and pixels across and down. All 0 for an unknown one.
struct Block {
    bytes: i64,
    width: i64,
    height: i64,
}

impl Block {
    /// 141E98FD0, 141E990B0, 141E99180
    fn of(format: u32) -> Self {
        let (bytes, width, height) = match format {
            1..=4 => (16, 1, 1),
            5..=8 => (12, 1, 1),
            9..=22 => (8, 1, 1),
            23..=47 => (4, 1, 1),
            48..=59 => (2, 1, 1),
            60..=65 => (1, 1, 1),
            66 => (8, 8, 1),
            67 => (4, 1, 1),
            68 | 69 => (4, 2, 1),
            70..=72 | 79..=81 => (8, 4, 4),
            73..=78 | 82..=84 | 94..=99 => (16, 4, 4),
            85 | 86 => (2, 1, 1),
            87..=93 => (4, 1, 1),
            _ => (0, 0, 0),
        };
        Self { bytes, width, height }
    }

    /// Bytes in one mip level, for a known format.
    fn level(&self, width: u32, height: u32, level: u32) -> f64 {
        let across = (side(width, level) + self.width - 1) / self.width;
        let down = (side(height, level) + self.height - 1) / self.height;
        across as f64 * down as f64 * self.bytes as f64
    }
}

/// Formats that store pixels alike, whatever they are used for.
fn family(format: u32) -> Cow<'static, str> {
    match format {
        70..=72 => "BC1 (DXT1)",
        73..=75 => "BC2 (DXT3)",
        76..=78 => "BC3 (DXT5)",
        79..=81 => "BC4",
        82..=84 => "BC5",
        94..=96 => "BC6H",
        97..=99 => "BC7",
        27..=32 => "RGBA colour",
        87 | 90 | 91 => "BGRA colour",
        88 | 92 | 93 => "BGRX colour",
        61 | 65 => "8-bit values",
        _ => return format!("DXGI format {format}").into(),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use sb_containers::Game;

    use crate::testing;

    #[test]
    fn blocks_that_never_go_on_end() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/tpf/old.tpf");
        let mut data = std::fs::read(path).unwrap();
        // The third texture has two blocks. With this size, which wraps, each is where the one before is
        data[0x50..][..4].copy_from_slice(&0xFFFF_FFF8_u32.to_le_bytes());
        let mut check = |count: u32| {
            data[0x48..][..4].copy_from_slice(&count.to_le_bytes());
            testing::read("TpfGameReader", Game::Ds1r, "a.tpf", &data).unwrap().unwrap().issues
        };
        assert_eq!(check(u32::MAX), check(1));
    }
}
