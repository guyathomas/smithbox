use crate::records::{ColorTransform, Filter, Matrix, Rect};
use crate::shapes::ShapeFill;
use crate::swf::{SwfReader, SwfWriter};
use sb_io::{Color, Error, Result};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::fmt::{Display, Formatter};

/// The code of a tag, up to 0x3FF. Any code can be read and written; those seen in FromSoftware's movies have a name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TagCode(pub u16);

macro_rules! tag_codes {
    ($($name:ident $constant:ident = $value:literal,)*) => {
        impl TagCode {
            $(pub const $constant: Self = Self($value);)*

            pub fn name(self) -> Option<&'static str> {
                match self.0 {
                    $($value => Some(stringify!($name)),)*
                    _ => None,
                }
            }
        }
    };
}

tag_codes! {
    End END = 0,
    ShowFrame SHOW_FRAME = 1,
    DefineShape DEFINE_SHAPE = 2,
    PlaceObject PLACE_OBJECT = 4,
    RemoveObject REMOVE_OBJECT = 5,
    DefineBits DEFINE_BITS = 6,
    DefineButton DEFINE_BUTTON = 7,
    SetBackgroundColor SET_BACKGROUND_COLOR = 9,
    DefineFont DEFINE_FONT = 10,
    DefineText DEFINE_TEXT = 11,
    DoAction DO_ACTION = 12,
    DefineBitsLossless DEFINE_BITS_LOSSLESS = 20,
    DefineBitsJPEG2 DEFINE_BITS_JPEG2 = 21,
    DefineShape2 DEFINE_SHAPE2 = 22,
    Protect PROTECT = 24,
    PlaceObject2 PLACE_OBJECT2 = 26,
    RemoveObject2 REMOVE_OBJECT2 = 28,
    DefineShape3 DEFINE_SHAPE3 = 32,
    DefineText2 DEFINE_TEXT2 = 33,
    DefineButton2 DEFINE_BUTTON2 = 34,
    DefineBitsJPEG3 DEFINE_BITS_JPEG3 = 35,
    DefineBitsLossless2 DEFINE_BITS_LOSSLESS2 = 36,
    DefineEditText DEFINE_EDIT_TEXT = 37,
    DefineSprite DEFINE_SPRITE = 39,
    FrameLabel FRAME_LABEL = 43,
    DefineMorphShape DEFINE_MORPH_SHAPE = 46,
    DefineFont2 DEFINE_FONT2 = 48,
    ExportAssets EXPORT_ASSETS = 56,
    ImportAssets IMPORT_ASSETS = 57,
    DoInitAction DO_INIT_ACTION = 59,
    FileAttributes FILE_ATTRIBUTES = 69,
    PlaceObject3 PLACE_OBJECT3 = 70,
    ImportAssets2 IMPORT_ASSETS2 = 71,
    DoABCDefine DO_ABC_DEFINE = 72,
    DefineFontAlignZones DEFINE_FONT_ALIGN_ZONES = 73,
    CSMTextSettings CSM_TEXT_SETTINGS = 74,
    DefineFont3 DEFINE_FONT3 = 75,
    SymbolClass SYMBOL_CLASS = 76,
    Metadata METADATA = 77,
    DefineScalingGrid DEFINE_SCALING_GRID = 78,
    DoABC DO_ABC = 82,
    DefineShape4 DEFINE_SHAPE4 = 83,
    DefineMorphShape2 DEFINE_MORPH_SHAPE2 = 84,
    DefineSceneAndFrameLabelData DEFINE_SCENE_AND_FRAME_LABEL_DATA = 86,
    DefineFontName DEFINE_FONT_NAME = 88,
    DefineBitsJPEG4 DEFINE_BITS_JPEG4 = 90,
    GfxExporterInfo GFX_EXPORTER_INFO = 1000,
    GfxDefineExternalImage GFX_DEFINE_EXTERNAL_IMAGE = 1001,
    GfxFontTextureInfo GFX_FONT_TEXTURE_INFO = 1002,
    GfxDefineExternalGradient GFX_DEFINE_EXTERNAL_GRADIENT = 1003,
    GfxDefineGradientMap GFX_DEFINE_GRADIENT_MAP = 1004,
    GfxDefineCompactedFont GFX_DEFINE_COMPACTED_FONT = 1005,
    GfxDefineExternalSound GFX_DEFINE_EXTERNAL_SOUND = 1006,
    GfxDefineExternalStreamSound GFX_DEFINE_EXTERNAL_STREAM_SOUND = 1007,
    GfxDefineSubImage GFX_DEFINE_SUB_IMAGE = 1008,
    GfxDefineExternalImage2 GFX_DEFINE_EXTERNAL_IMAGE2 = 1009,
}

impl Display for TagCode {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        match self.name() {
            Some(name) => f.write_str(name),
            None => write!(f, "Tag{}", self.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    pub code: TagCode,
    /// Whether the header is the long, 6-byte one. Flash wrote it for some short tags. Bodies of 63 bytes or more always
    /// have it.
    pub long_header: bool,
    pub body: TagBody,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TagBody {
    /// Of any tag without a type below, or whose fields wouldn't be written back to the same bytes.
    Raw(Vec<u8>),
    PlaceObject(Box<PlaceObject>),
    RemoveObject2(RemoveObject2),
    DefineSprite(Box<DefineSprite>),
    DefineEditText(Box<DefineEditText>),
    DefineShape(Box<DefineShape>),
    DefineExternalImage2(Box<DefineExternalImage2>),
    FrameLabel(Box<FrameLabel>),
}

/// Sprites in sprites aren't valid SWF, though both C# and this read them. Further down they stay raw: every level
/// takes stack space, and time for all that is in it.
const MAX_DEPTH: u32 = 64;

/// Where a tag is read, and where to note the ones that are kept raw.
pub(crate) struct Context<'a> {
    pub fallbacks: &'a mut Vec<String>,
    depth: u32,
}

impl<'a> Context<'a> {
    pub fn new(fallbacks: &'a mut Vec<String>) -> Self {
        Self { fallbacks, depth: 0 }
    }
}

impl Tag {
    pub fn new(code: TagCode, body: TagBody) -> Self {
        Self { code, long_header: false, body }
    }

    fn read(code: TagCode, long_header: bool, data: &[u8], context: &mut Context) -> Self {
        let body = match Self::read_typed(code, data, context) {
            Ok(None) => None,
            Ok(Some(body)) => {
                let tag = Self { code, long_header, body };
                match tag.to_bytes() {
                    Ok(written) if written == data => return tag,
                    Ok(_) => Some("re-encode differs".to_owned()),
                    Err(e) => Some(e.to_string()),
                }
            }
            Err(e) => Some(e.to_string()),
        };
        if let Some(reason) = body {
            context.fallbacks.push(format!("{code}: {reason}"));
        }
        Self { code, long_header, body: TagBody::Raw(data.to_vec()) }
    }

    fn read_typed(code: TagCode, data: &[u8], context: &mut Context) -> Result<Option<TagBody>> {
        Ok(Some(match code {
            TagCode::PLACE_OBJECT2 | TagCode::PLACE_OBJECT3 => {
                TagBody::PlaceObject(Box::new(PlaceObject::read(code, data)?))
            }
            TagCode::REMOVE_OBJECT2 => TagBody::RemoveObject2(RemoveObject2::read(data)?),
            TagCode::DEFINE_SPRITE => TagBody::DefineSprite(Box::new(DefineSprite::read(data, context)?)),
            TagCode::DEFINE_EDIT_TEXT => TagBody::DefineEditText(Box::new(DefineEditText::read(data)?)),
            TagCode::DEFINE_SHAPE | TagCode::DEFINE_SHAPE2 | TagCode::DEFINE_SHAPE3 | TagCode::DEFINE_SHAPE4 => {
                TagBody::DefineShape(Box::new(DefineShape::read(code, data)?))
            }
            TagCode::GFX_DEFINE_EXTERNAL_IMAGE2 => {
                TagBody::DefineExternalImage2(Box::new(DefineExternalImage2::read(data)?))
            }
            TagCode::FRAME_LABEL => TagBody::FrameLabel(Box::new(FrameLabel::read(data)?)),
            _ => return Ok(None),
        }))
    }

    /// The body as it would be written now. With [`Self::set_bytes`], a snapshot for undo.
    pub fn to_bytes(&self) -> Result<Cow<'_, [u8]>> {
        Ok(Cow::Owned(match &self.body {
            TagBody::Raw(data) => return Ok(Cow::Borrowed(data)),
            TagBody::PlaceObject(tag) => tag.write(self.code)?,
            TagBody::RemoveObject2(tag) => tag.depth.to_le_bytes().to_vec(),
            TagBody::DefineSprite(tag) => tag.write()?,
            TagBody::DefineEditText(tag) => tag.write()?,
            TagBody::DefineShape(tag) => tag.write(self.code)?,
            TagBody::DefineExternalImage2(tag) => tag.write()?,
            TagBody::FrameLabel(tag) => tag.write()?,
        }))
    }

    /// Restores the fields from a body, or leaves them as they are if it can't be read. Not for sprites.
    pub fn set_bytes(&mut self, data: &[u8]) -> Result<()> {
        self.body = match &self.body {
            TagBody::DefineSprite(_) => {
                return Err(Error::invalid_operation("A DefineSprite cannot be restored from bytes."))
            }
            TagBody::Raw(_) => TagBody::Raw(data.to_vec()),
            TagBody::PlaceObject(_) => TagBody::PlaceObject(Box::new(PlaceObject::read(self.code, data)?)),
            TagBody::RemoveObject2(_) => TagBody::RemoveObject2(RemoveObject2::read(data)?),
            TagBody::DefineEditText(_) => TagBody::DefineEditText(Box::new(DefineEditText::read(data)?)),
            TagBody::DefineShape(_) => TagBody::DefineShape(Box::new(DefineShape::read(self.code, data)?)),
            TagBody::DefineExternalImage2(_) => {
                TagBody::DefineExternalImage2(Box::new(DefineExternalImage2::read(data)?))
            }
            TagBody::FrameLabel(_) => TagBody::FrameLabel(Box::new(FrameLabel::read(data)?)),
        };
        Ok(())
    }

    /// The character this tag defines. Tags of a type above that stayed raw count as defining none.
    pub fn defined_character_id(&self) -> Option<i32> {
        match &self.body {
            TagBody::DefineSprite(tag) => Some(tag.id.into()),
            TagBody::DefineEditText(tag) => Some(tag.id.into()),
            TagBody::DefineShape(tag) => Some(tag.id.into()),
            // C# has the IDs signed
            TagBody::DefineExternalImage2(tag) => Some(tag.id as i32),
            TagBody::Raw(data) => match self.code {
                TagCode::DEFINE_BITS
                | TagCode::DEFINE_BUTTON
                | TagCode::DEFINE_FONT
                | TagCode::DEFINE_TEXT
                | TagCode::DEFINE_BITS_LOSSLESS
                | TagCode::DEFINE_BITS_JPEG2
                | TagCode::DEFINE_TEXT2
                | TagCode::DEFINE_BUTTON2
                | TagCode::DEFINE_BITS_JPEG3
                | TagCode::DEFINE_BITS_LOSSLESS2
                | TagCode::DEFINE_MORPH_SHAPE
                | TagCode::DEFINE_FONT2
                | TagCode::DEFINE_FONT3
                | TagCode::DEFINE_MORPH_SHAPE2
                | TagCode::DEFINE_BITS_JPEG4
                | TagCode::GFX_DEFINE_EXTERNAL_IMAGE
                | TagCode::GFX_DEFINE_SUB_IMAGE => data.first_chunk().map(|id| u16::from_le_bytes(*id).into()),
                _ => None,
            },
            _ => None,
        }
    }

    /// The first fill style of a shape.
    pub fn first_fill(&self) -> Option<ShapeFill> {
        let version = match self.code {
            TagCode::DEFINE_SHAPE2 => 2,
            TagCode::DEFINE_SHAPE3 => 3,
            TagCode::DEFINE_SHAPE4 => 4,
            _ => 1,
        };
        match &self.body {
            TagBody::DefineShape(shape) => shape.first_fill(version),
            _ => None,
        }
    }
}

/// For display.
impl Display for Tag {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        match &self.body {
            TagBody::PlaceObject(tag) => {
                write!(f, "{} depth {}", self.code, tag.depth)?;
                tag.name.as_ref().map_or(Ok(()), |name| write!(f, " '{name}'"))
            }
            TagBody::DefineSprite(tag) => write!(f, "DefineSprite {}", tag.id),
            TagBody::DefineEditText(tag) => write!(f, "DefineEditText {}", tag.id),
            TagBody::DefineShape(tag) => write!(f, "{} {}", self.code, tag.id),
            TagBody::DefineExternalImage2(tag) => write!(f, "ExternalImage {} {}", tag.id, tag.file_name),
            TagBody::FrameLabel(tag) => write!(f, "FrameLabel '{}'", tag.name),
            TagBody::Raw(_) | TagBody::RemoveObject2(_) => self.code.fmt(f),
        }
    }
}

/// Reads the tags of a timeline up to its End tag, or to the end of the data. Returns what follows the End tag as well.
pub(crate) fn read_tags<'a>(mut data: &'a [u8], context: &mut Context) -> Result<(Vec<Tag>, &'a [u8])> {
    let mut tags = Vec::new();
    while !data.is_empty() {
        let truncated = || Error::invalid_data("Truncated tag header.");
        let (header, rest) = data.split_first_chunk().ok_or_else(truncated)?;
        data = rest;
        let header = u16::from_le_bytes(*header);
        let code = TagCode(header >> 6);
        let mut length = i32::from(header & 0x3F);
        let long_header = length == 0x3F;
        if long_header {
            let (long_length, rest) = data.split_first_chunk().ok_or_else(truncated)?;
            data = rest;
            length = i32::from_le_bytes(*long_length);
        }
        let (body, rest) =
            usize::try_from(length).ok().and_then(|length| data.split_at_checked(length)).ok_or_else(|| {
                Error::invalid_data(format!("{} tag runs past the end of its timeline.", unnamed_as_number(code)))
            })?;
        data = rest;
        tags.push(Tag::read(code, long_header, body, context));
        if code == TagCode::END {
            break;
        }
    }
    Ok((tags, data))
}

fn unnamed_as_number(code: TagCode) -> String {
    code.name().map_or_else(|| code.0.to_string(), str::to_owned)
}

pub(crate) fn write_tags(tags: &[Tag], out: &mut Vec<u8>) -> Result<()> {
    for tag in tags {
        let data = tag.to_bytes()?;
        let code = tag.code.0;
        if code > 0x3FF {
            return Err(Error::invalid_operation(format!("Tag code {code} does not fit the header.")));
        }
        if !tag.long_header && data.len() < 0x3F {
            out.extend((code << 6 | data.len() as u16).to_le_bytes());
        } else {
            let length = i32::try_from(data.len())
                .map_err(|_| Error::invalid_operation(format!("The {} tag is too large.", tag.code)))?;
            out.extend((code << 6 | 0x3F).to_le_bytes());
            out.extend(length.to_le_bytes());
        }
        out.extend_from_slice(&data);
    }
    Ok(())
}

/// PlaceObject2 and PlaceObject3: adds an instance at a depth of the current timeline, or changes the one there. What
/// is `None` is absent from the tag. PlaceObject2 can't store what is said to be for PlaceObject3, and drops it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceObject {
    /// Changes the instance already at the depth, or with a character ID replaces its character.
    pub r#move: bool,
    /// PlaceObject3 only: the character is a bitmap placed directly (DefineExternalImage2).
    pub has_image: bool,
    /// PlaceObject3 only: the reserved top flag bit.
    pub reserved: bool,
    /// Higher is in front.
    pub depth: u16,
    /// PlaceObject3 only: the class to instantiate.
    pub class_name: Option<String>,
    pub character_id: Option<u16>,
    pub matrix: Option<Matrix>,
    pub color_transform: Option<ColorTransform>,
    /// Morph ratio, also used as a key by some exporters.
    pub ratio: Option<u16>,
    /// The game finds elements by the path of these names, so renaming breaks its lookups.
    pub name: Option<String>,
    /// This instance masks the depths up to this one.
    pub clip_depth: Option<u16>,
    /// PlaceObject3 only.
    pub filters: Option<Vec<Filter>>,
    /// PlaceObject3 only: SWF values, 0 and 1 are normal.
    pub blend_mode: Option<u8>,
    /// PlaceObject3 only.
    pub bitmap_cache: Option<u8>,
    /// PlaceObject3 only.
    pub visible: Option<u8>,
    /// PlaceObject3 only.
    pub background_color: Option<Color>,
    /// Clip event actions (AS2), raw. None of the FromSoftware movies have any.
    pub clip_actions: Option<Vec<u8>>,
}

impl PlaceObject {
    fn read(code: TagCode, data: &[u8]) -> Result<Self> {
        let mut r = SwfReader::new(data);
        let flags = r.u8()?;
        let flags3 = if code == TagCode::PLACE_OBJECT3 { r.u8()? } else { 0 };
        let (has, has3) = (|bit: u8| flags & bit != 0, |bit: u8| flags3 & bit != 0);
        let mut tag =
            Self { r#move: has(0x01), has_image: has3(0x10), reserved: has3(0x80), depth: r.u16()?, ..Self::default() };
        // The specification also has a class name for an image with a character, but the files don't
        if has3(0x08) {
            tag.class_name = Some(r.string()?);
        }
        if has(0x02) {
            tag.character_id = Some(r.u16()?);
        }
        if has(0x04) {
            tag.matrix = Some(Matrix::read(&mut r)?);
        }
        if has(0x08) {
            tag.color_transform = Some(ColorTransform::read(&mut r)?);
        }
        if has(0x10) {
            tag.ratio = Some(r.u16()?);
        }
        if has(0x20) {
            tag.name = Some(r.string()?);
        }
        if has(0x40) {
            tag.clip_depth = Some(r.u16()?);
        }
        if has3(0x01) {
            let count = r.u8()?;
            tag.filters = Some((0..count).map(|_| Filter::read(&mut r)).collect::<Result<_>>()?);
        }
        if has3(0x02) {
            tag.blend_mode = Some(r.u8()?);
        }
        if has3(0x04) {
            tag.bitmap_cache = Some(r.u8()?);
        }
        if has3(0x20) {
            tag.visible = Some(r.u8()?);
        }
        if has3(0x40) {
            tag.background_color = Some(read_color(&mut r)?);
        }
        if has(0x80) {
            tag.clip_actions = Some(r.rest().to_vec());
        }
        r.finish("PlaceObject has bytes past its fields.")?;
        Ok(tag)
    }

    fn write(&self, code: TagCode) -> Result<Vec<u8>> {
        let is_3 = code == TagCode::PLACE_OBJECT3;
        let mut w = SwfWriter::default();
        w.u8(flags([
            self.r#move,
            self.character_id.is_some(),
            self.matrix.is_some(),
            self.color_transform.is_some(),
            self.ratio.is_some(),
            self.name.is_some(),
            self.clip_depth.is_some(),
            self.clip_actions.is_some(),
        ]));
        if is_3 {
            w.u8(flags([
                self.filters.is_some(),
                self.blend_mode.is_some(),
                self.bitmap_cache.is_some(),
                self.class_name.is_some(),
                self.has_image,
                self.visible.is_some(),
                self.background_color.is_some(),
                self.reserved,
            ]));
        }
        w.u16(self.depth);
        if let Some(name) = self.class_name.as_ref().filter(|_| is_3) {
            w.string(name)?;
        }
        if let Some(id) = self.character_id {
            w.u16(id);
        }
        if let Some(matrix) = &self.matrix {
            matrix.write(&mut w)?;
        }
        if let Some(transform) = &self.color_transform {
            transform.write(&mut w)?;
        }
        if let Some(ratio) = self.ratio {
            w.u16(ratio);
        }
        if let Some(name) = &self.name {
            w.string(name)?;
        }
        if let Some(depth) = self.clip_depth {
            w.u16(depth);
        }
        if is_3 {
            if let Some(filters) = &self.filters {
                let count = u8::try_from(filters.len());
                w.u8(count.map_err(|_| Error::invalid_operation("An instance can't have more than 255 filters."))?);
                filters.iter().try_for_each(|filter| filter.write(&mut w))?;
            }
            for value in [self.blend_mode, self.bitmap_cache, self.visible].into_iter().flatten() {
                w.u8(value);
            }
            if let Some(color) = self.background_color {
                write_color(&mut w, color);
            }
        }
        if let Some(actions) = &self.clip_actions {
            w.bytes(actions);
        }
        Ok(w.finish())
    }
}

/// The first is the lowest bit.
fn flags(bits: [bool; 8]) -> u8 {
    bits.iter().rev().fold(0, |flags, &bit| flags << 1 | u8::from(bit))
}

fn read_color(r: &mut SwfReader) -> Result<Color> {
    Ok(Color { r: r.u8()?, g: r.u8()?, b: r.u8()?, a: r.u8()? })
}

fn write_color(w: &mut SwfWriter, c: Color) {
    w.bytes(&[c.r, c.g, c.b, c.a]);
}

/// Removes the instance at a depth of the current timeline.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoveObject2 {
    pub depth: u16,
}

impl RemoveObject2 {
    fn read(data: &[u8]) -> Result<Self> {
        let mut r = SwfReader::new(data);
        let depth = r.u16()?;
        r.finish("RemoveObject2 has extra bytes.")?;
        Ok(Self { depth })
    }
}

/// A MovieClip symbol with its own timeline.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefineSprite {
    pub id: u16,
    /// Only informative: the ShowFrame tags are what the player plays.
    pub frame_count: u16,
    pub tags: Vec<Tag>,
}

impl DefineSprite {
    fn read(data: &[u8], context: &mut Context) -> Result<Self> {
        if context.depth == MAX_DEPTH {
            return Err(Error::invalid_data("The sprite is nested too deeply."));
        }
        let mut r = SwfReader::new(data);
        let (id, frame_count) = (r.u16()?, r.u16()?);
        context.depth += 1;
        let result = read_tags(r.rest(), context);
        context.depth -= 1;
        let (tags, after) = result?;
        if !after.is_empty() {
            return Err(Error::invalid_data("DefineSprite has bytes after its End tag."));
        }
        Ok(Self { id, frame_count, tags })
    }

    fn write(&self) -> Result<Vec<u8>> {
        let mut w = SwfWriter::default();
        w.u16(self.id);
        w.u16(self.frame_count);
        let mut data = w.finish();
        write_tags(&self.tags, &mut data)?;
        Ok(data)
    }
}

/// Horizontal text alignment. Unknown values are kept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TextAlign(pub u8);

impl TextAlign {
    pub const LEFT: Self = Self(0);
    pub const RIGHT: Self = Self(1);
    pub const CENTER: Self = Self(2);
    pub const JUSTIFY: Self = Self(3);
}

/// Margins, indent and leading are in twips.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditTextLayout {
    pub align: TextAlign,
    pub left_margin: u16,
    pub right_margin: u16,
    /// Of the first line.
    pub indent: u16,
    /// Extra line spacing.
    pub leading: i16,
}

/// A text field. The game sets the shown text itself, so `initial_text` is mostly the author's placeholder. What is
/// `None` is absent from the tag.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefineEditText {
    pub id: u16,
    /// The text box, relative to the instance.
    pub bounds: Rect,
    pub word_wrap: bool,
    pub multiline: bool,
    pub password: bool,
    pub read_only: bool,
    /// Resizes to fit the text.
    pub auto_size: bool,
    pub no_select: bool,
    pub border: bool,
    /// Was a static text in the authoring tool.
    pub was_static: bool,
    pub html: bool,
    /// Renders with the font's glyph outlines.
    pub use_outlines: bool,
    pub font_id: Option<u16>,
    pub font_class: Option<String>,
    /// In twips. Only stored with a font ID or class.
    pub font_height: u16,
    pub text_color: Option<Color>,
    pub max_length: Option<u16>,
    pub layout: Option<EditTextLayout>,
    /// The bound variable, empty for none.
    pub variable_name: String,
    pub initial_text: Option<String>,
}

impl DefineEditText {
    fn read(data: &[u8]) -> Result<Self> {
        let mut r = SwfReader::new(data);
        let mut tag = Self { id: r.u16()?, bounds: Rect::read(&mut r)?, ..Self::default() };
        let (flags1, flags2) = (r.u8()?, r.u8()?);
        let (has1, has2) = (|bit: u8| flags1 & bit != 0, |bit: u8| flags2 & bit != 0);
        tag.word_wrap = has1(0x40);
        tag.multiline = has1(0x20);
        tag.password = has1(0x10);
        tag.read_only = has1(0x08);
        tag.auto_size = has2(0x40);
        tag.no_select = has2(0x10);
        tag.border = has2(0x08);
        tag.was_static = has2(0x04);
        tag.html = has2(0x02);
        tag.use_outlines = has2(0x01);
        if has1(0x01) {
            tag.font_id = Some(r.u16()?);
        }
        if has2(0x80) {
            tag.font_class = Some(r.string()?);
        }
        if tag.has_font() {
            tag.font_height = r.u16()?;
        }
        if has1(0x04) {
            tag.text_color = Some(read_color(&mut r)?);
        }
        if has1(0x02) {
            tag.max_length = Some(r.u16()?);
        }
        if has2(0x20) {
            tag.layout = Some(EditTextLayout {
                align: TextAlign(r.u8()?),
                left_margin: r.u16()?,
                right_margin: r.u16()?,
                indent: r.u16()?,
                leading: r.i16()?,
            });
        }
        tag.variable_name = r.string()?;
        if has1(0x80) {
            tag.initial_text = Some(r.string()?);
        }
        r.finish("DefineEditText has bytes past its fields.")?;
        Ok(tag)
    }

    fn has_font(&self) -> bool {
        self.font_id.is_some() || self.font_class.is_some()
    }

    fn write(&self) -> Result<Vec<u8>> {
        let mut w = SwfWriter::default();
        w.u16(self.id);
        self.bounds.write(&mut w)?;
        w.u8(flags([
            self.font_id.is_some(),
            self.max_length.is_some(),
            self.text_color.is_some(),
            self.read_only,
            self.password,
            self.multiline,
            self.word_wrap,
            self.initial_text.is_some(),
        ]));
        w.u8(flags([
            self.use_outlines,
            self.html,
            self.was_static,
            self.border,
            self.no_select,
            self.layout.is_some(),
            self.auto_size,
            self.font_class.is_some(),
        ]));
        if let Some(id) = self.font_id {
            w.u16(id);
        }
        if let Some(class) = &self.font_class {
            w.string(class)?;
        }
        if self.has_font() {
            w.u16(self.font_height);
        }
        if let Some(color) = self.text_color {
            write_color(&mut w, color);
        }
        if let Some(length) = self.max_length {
            w.u16(length);
        }
        if let Some(layout) = &self.layout {
            w.u8(layout.align.0);
            w.u16(layout.left_margin);
            w.u16(layout.right_margin);
            w.u16(layout.indent);
            w.i16(layout.leading);
        }
        w.string(&self.variable_name)?;
        if let Some(text) = &self.initial_text {
            w.string(text)?;
        }
        Ok(w.finish())
    }
}

/// A vector shape: DefineShape, DefineShape2, 3 and 4.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefineShape {
    pub id: u16,
    /// Strokes included.
    pub bounds: Rect,
    /// DefineShape4 only, which must have it: the bounds without strokes.
    pub edge_bounds: Option<Rect>,
    /// DefineShape4 only: scaling-stroke and winding flags.
    pub shape4_flags: u8,
    /// Fill styles, line styles and shape records, raw.
    pub records: Vec<u8>,
}

impl DefineShape {
    fn read(code: TagCode, data: &[u8]) -> Result<Self> {
        let mut r = SwfReader::new(data);
        let mut tag = Self { id: r.u16()?, bounds: Rect::read(&mut r)?, ..Self::default() };
        if code == TagCode::DEFINE_SHAPE4 {
            tag.edge_bounds = Some(Rect::read(&mut r)?);
            tag.shape4_flags = r.u8()?;
        }
        tag.records = r.rest().to_vec();
        Ok(tag)
    }

    fn write(&self, code: TagCode) -> Result<Vec<u8>> {
        let mut w = SwfWriter::default();
        w.u16(self.id);
        self.bounds.write(&mut w)?;
        if code == TagCode::DEFINE_SHAPE4 {
            let missing = || Error::invalid_operation(format!("The DefineShape4 {} has no edge bounds.", self.id));
            self.edge_bounds.as_ref().ok_or_else(missing)?.write(&mut w)?;
            w.u8(self.shape4_flags);
        }
        w.bytes(&self.records);
        Ok(w.finish())
    }
}

/// GfxDefineExternalImage2: a bitmap from outside the movie. The game looks the file name (a .tga) up in the layouts of
/// the menu texture atlases.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefineExternalImage2 {
    pub id: u32,
    /// 13 in the FromSoftware movies.
    pub bitmap_format: u16,
    /// The size the image is shown at, in pixels.
    pub target_width: u16,
    pub target_height: u16,
    pub export_name: String,
    pub file_name: String,
    /// Bytes after the file name. None in the FromSoftware movies.
    pub extra: Vec<u8>,
}

impl DefineExternalImage2 {
    fn read(data: &[u8]) -> Result<Self> {
        let mut r = SwfReader::new(data);
        Ok(Self {
            id: r.u32()?,
            bitmap_format: r.u16()?,
            target_width: r.u16()?,
            target_height: r.u16()?,
            export_name: r.prefixed_string()?,
            file_name: r.prefixed_string()?,
            extra: r.rest().to_vec(),
        })
    }

    fn write(&self) -> Result<Vec<u8>> {
        let mut w = SwfWriter::default();
        w.u32(self.id);
        w.u16(self.bitmap_format);
        w.u16(self.target_width);
        w.u16(self.target_height);
        w.prefixed_string(&self.export_name)?;
        w.prefixed_string(&self.file_name)?;
        w.bytes(&self.extra);
        Ok(w.finish())
    }
}

/// Names the current frame. The game jumps to labels by name, so renaming breaks it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameLabel {
    pub name: String,
    /// Bytes after the name (the named-anchor flag).
    pub extra: Vec<u8>,
}

impl FrameLabel {
    fn read(data: &[u8]) -> Result<Self> {
        let mut r = SwfReader::new(data);
        Ok(Self { name: r.string()?, extra: r.rest().to_vec() })
    }

    fn write(&self) -> Result<Vec<u8>> {
        let mut w = SwfWriter::default();
        w.string(&self.name)?;
        w.bytes(&self.extra);
        Ok(w.finish())
    }
}
