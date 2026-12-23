use crate::records::Rect;
use crate::swf::{SwfReader, SwfWriter};
use crate::tags::{read_tags, write_tags, Context, Tag, TagBody};
use crate::zlib;
use sb_io::{encoding, Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const HEADER_SIZE: usize = 8;

/// A Scaleform GFx movie. Extension: .gfx
///
/// Tags with a type (placements, sprites, texts, shapes, external images, frame labels) are only read as such when that
/// gives back the same bytes. All others keep their raw body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gfx {
    /// GFX, or CFX for a compressed movie. FWS and CWS are the same for a plain SWF.
    pub signature: String,
    /// The SWF version: 11 in most movies, 43 in NR's.
    pub version: u8,
    /// The stage: 1920x1080 pixels for menus, 550x400 for font libraries.
    pub frame_size: Rect,
    /// 8.8 fixed point.
    pub frame_rate: u16,
    /// Of the root timeline.
    pub frame_count: u16,
    /// The root timeline, its End tag included.
    pub tags: Vec<Tag>,
    /// Bytes after the root's End tag. None in the games' files.
    pub after_end: Vec<u8>,
    /// The PC movies are filled up with zeroes to a multiple of 16 bytes, which the header's length doesn't count. 0
    /// for no padding, which is also what a movie that happens to need none is read as.
    pub padding_alignment: u32,
    /// Bytes past the header's length that aren't such padding. Not written if there is an alignment, or if the movie is
    /// compressed.
    pub trailing: Vec<u8>,
    /// The tags with a type that were kept raw when the file was read, and why.
    pub typed_fallbacks: Vec<String>,
}

impl Default for Gfx {
    fn default() -> Self {
        Self {
            signature: "GFX".to_owned(),
            version: 11,
            frame_size: Rect::default(),
            frame_rate: 0,
            frame_count: 0,
            tags: Vec::new(),
            after_end: Vec::new(),
            padding_alignment: 0,
            trailing: Vec::new(),
            typed_fallbacks: Vec::new(),
        }
    }
}

impl Gfx {
    pub fn frames_per_second(&self) -> f32 {
        f32::from(self.frame_rate) / 256.0
    }

    pub fn is_compressed(&self) -> bool {
        matches!(self.signature.as_str(), "CFX" | "CWS")
    }

    /// Every tag, with those in sprites after their sprite.
    pub fn all_tags(&self) -> AllTags<'_> {
        AllTags { stack: vec![self.tags.iter()] }
    }

    /// The characters this movie defines, by ID. Of several with the same ID the last counts. Imported ones (fonts from
    /// font.swf) aren't included.
    pub fn characters(&self) -> BTreeMap<i32, &Tag> {
        self.all_tags().filter_map(|tag| Some((tag.defined_character_id()?, tag))).collect()
    }

    fn write_body(&self) -> Result<Vec<u8>> {
        let mut w = SwfWriter::default();
        self.frame_size.write(&mut w)?;
        w.u16(self.frame_rate);
        w.u16(self.frame_count);
        let mut body = w.finish();
        write_tags(&self.tags, &mut body)?;
        body.extend_from_slice(&self.after_end);
        Ok(body)
    }
}

impl SoulsFile for Gfx {
    fn matches(br: &mut Reader) -> Result<bool> {
        if br.length() < HEADER_SIZE as i64 {
            return Ok(false);
        }
        Ok(matches!(br.get_ascii_len(0, 3)?.as_str(), "GFX" | "CFX" | "FWS" | "CWS"))
    }

    /// The signature isn't checked, as in C#.
    fn read_from(br: &mut Reader) -> Result<Self> {
        br.set_position(0);
        br.big_endian = false;
        let signature = br.read_ascii_len(3)?;
        let mut gfx = Self { signature, version: br.read_u8()?, ..Self::default() };
        let length = br.read_i32()?;
        let file = br.data();

        let decompressed;
        let body = if gfx.is_compressed() {
            // C# drops what comes after the compressed data, and doesn't check the length
            decompressed = zlib::decompress(&file[HEADER_SIZE..])?;
            &decompressed
        } else {
            let Some((movie, tail)) = usize::try_from(length)
                .ok()
                .filter(|&length| length >= HEADER_SIZE)
                .and_then(|length| file.split_at_checked(length))
            else {
                return Err(Error::invalid_data(format!(
                    "GFX header length {length} does not fit a {} byte file.",
                    file.len()
                )));
            };
            if !tail.is_empty() && tail.len() < 16 && file.len().is_multiple_of(16) && tail.iter().all(|&b| b == 0) {
                gfx.padding_alignment = 16;
            } else {
                gfx.trailing = tail.to_vec();
            }
            &movie[HEADER_SIZE..]
        };

        let mut r = SwfReader::new(body);
        gfx.frame_size = Rect::read(&mut r)?;
        gfx.frame_rate = r.u16()?;
        gfx.frame_count = r.u16()?;
        let (tags, after_end) = read_tags(r.rest(), &mut Context::new(&mut gfx.typed_fallbacks))?;
        gfx.tags = tags;
        gfx.after_end = after_end.to_vec();
        Ok(gfx)
    }

    fn validate(&self) -> Result<()> {
        if encoding::encode_ascii(&self.signature).len() != 3 {
            return Err(Error::invalid_operation(format!("{:?} is not a movie signature.", self.signature)));
        }
        Ok(())
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let body = self.write_body()?;
        let start = bw.position();
        bw.big_endian = false;
        bw.write_ascii(&self.signature, false);
        bw.write_u8(self.version);
        let length = u32::try_from(HEADER_SIZE + body.len());
        bw.write_u32(length.map_err(|_| Error::invalid_operation("The movie is too large."))?);
        if self.is_compressed() {
            bw.write_bytes(&zlib::compress(&body)?);
            return Ok(());
        }
        bw.write_bytes(&body);
        if self.padding_alignment > 0 {
            bw.pad_relative(start, self.padding_alignment.into())?;
        } else {
            bw.write_bytes(&self.trailing);
        }
        Ok(())
    }
}

/// See [`Gfx::all_tags`].
#[derive(Debug, Clone)]
pub struct AllTags<'a> {
    stack: Vec<std::slice::Iter<'a, Tag>>,
}

impl<'a> Iterator for AllTags<'a> {
    type Item = &'a Tag;

    fn next(&mut self) -> Option<&'a Tag> {
        loop {
            match self.stack.last_mut()?.next() {
                None => {
                    self.stack.pop();
                }
                Some(tag) => {
                    if let TagBody::DefineSprite(sprite) = &tag.body {
                        self.stack.push(sprite.tags.iter());
                    }
                    return Some(tag);
                }
            }
        }
    }
}
