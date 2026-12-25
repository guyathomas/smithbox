//! TAE: controls when events happen during animations. Extension: .tae

mod animation;
mod color;
mod event;
mod event_group;
pub mod template;

use crate::util::{count, has_magic, stored_count};
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub use animation::{AnimMiniHeader, Animation, StandardMiniHeader};
pub use color::event_color;
pub use event::Event;
pub use event_group::{CutsceneEntity, CutsceneEntityType, EventGroup};
pub use template::{BankTemplate, EventTemplate, ParamType, ParamValue, ParameterTemplate, Parameters, Template};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaeFormat {
    /// Dark Souls 1.
    DS1,
    /// Scholar of the First Sin. The 32-bit original release of Dark Souls II isn't supported.
    SOTFS,
    /// Dark Souls III and Bloodborne.
    DS3,
    /// Sekiro and later.
    SDT,
    /// Demon's Souls.
    DES,
    /// Demon's Souls Remastered.
    DESR,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tae {
    pub format: TaeFormat,
    /// Version 0x1000A, used by cut characters of Demon's Souls.
    pub is_old_demons_souls_format_0x1000a: bool,
    /// Version 0x10000.
    pub is_old_demons_souls_format_0x10000: bool,
    /// The file read had a value in its header that the game doesn't accept, which writing corrects.
    pub has_error_and_needs_resave: bool,
    /// The second animation count, when it isn't the number of animations.
    pub anim_count2_value: Option<i64>,
    /// Only for DES and DS1 files.
    pub big_endian: bool,
    pub id: i32,
    /// Unknown.
    pub flags: [u8; 8],
    /// Two unknown flags as read, or None for the usual values of the format.
    pub unk_flags48: Option<(bool, bool)>,
    /// The file read had a zero first anim offset, which is written back as zero.
    pub no_first_anim_offset: bool,
    /// DES only: the skeleton name offset pointed at the anims table, which DES does for a time act without a skeleton
    /// name. It is written pointing there again while there is no name.
    pub des_skeleton_name_at_anims: bool,
    /// The two zero varints after the name offsets were left out, with the anims table right after the offsets (AC6
    /// /other/movtae.movtae). Written the same way while the time act still has no names.
    pub no_header_tail: bool,
    /// The skeleton and sib name offsets pointed at the same string (AC6 assets: both "AEG034_110.sib"). Written once
    /// again while the two names are the same.
    pub shared_name_offset: bool,
    /// Unknown .hkt file. Not read from SOTFS and DESR files.
    pub skeleton_name: Option<String>,
    /// Unknown .sib file. Not read from SOTFS and DESR files.
    pub sib_name: Option<String>,
    pub animations: Vec<Animation>,
    /// What set of events this TAE uses. Can be different within the same game, often in OBJ TAEs. Not stored in DES
    /// and DS1 files.
    pub event_bank: i64,
}

impl TaeFormat {
    /// The format as templates name it.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "DS1" => Self::DS1,
            "SOTFS" => Self::SOTFS,
            "DS3" | "BB" => Self::DS3,
            "SDT" => Self::SDT,
            "DES" => Self::DES,
            "DESR" => Self::DESR,
            _ => return None,
        })
    }

    /// Whether this is one of the formats up to DS1, whose files are laid out differently.
    fn is_early(self) -> bool {
        matches!(self, Self::DES | Self::DS1 | Self::DESR)
    }

    /// Whether offsets are 32-bit.
    fn is_short(self) -> bool {
        matches!(self, Self::DES | Self::DS1)
    }
}

impl Default for Tae {
    fn default() -> Self {
        Self::new(TaeFormat::DS1)
    }
}

impl Tae {
    pub fn new(format: TaeFormat) -> Self {
        Self {
            format,
            is_old_demons_souls_format_0x1000a: false,
            is_old_demons_souls_format_0x10000: false,
            has_error_and_needs_resave: false,
            anim_count2_value: None,
            big_endian: false,
            id: 0,
            flags: [0; 8],
            unk_flags48: None,
            no_first_anim_offset: false,
            des_skeleton_name_at_anims: false,
            no_header_tail: false,
            shared_name_offset: false,
            skeleton_name: None,
            sib_name: None,
            animations: Vec::new(),
            event_bank: 0,
        }
    }

    /// Reads the last part of the header: the skeleton and sib names, and where they are.
    fn read_names(&mut self, br: &mut Reader, anim_count: usize, anims_offset: i64) -> Result<()> {
        if self.big_endian && self.format != TaeFormat::SOTFS {
            br.assert_varint(&[0])?;
            br.assert_varint(&[0])?;
        }
        let skeleton_offset = br.read_varint()?;
        let sib_offset = br.read_varint()?;
        if self.format == TaeFormat::SOTFS {
            return Ok(());
        }

        if !self.big_endian {
            // AC6 movtae has no names and starts its anims table here, without the two zeros
            self.no_header_tail =
                anim_count > 0 && anims_offset == br.position() && skeleton_offset == 0 && sib_offset == 0;
            if !self.no_header_tail {
                br.assert_varint(&[0])?;
                br.assert_varint(&[0])?;
            }
        }

        // An empty name is written as an offset to where it would go, with no terminator: when nothing follows, that is
        // the anims table (AC6: 283 files had two 2-character names read from the first anim's ID). The writer gives
        // an empty one the same offset.
        let is_des = self.format == TaeFormat::DES;
        let mut read_name = |offset: i64| -> Result<Option<String>> {
            if offset == 0 {
                Ok(None)
            } else if !is_des && offset == anims_offset {
                Ok(Some(String::new()))
            } else {
                br.get_utf16(offset).map(Some)
            }
        };
        self.des_skeleton_name_at_anims = is_des && skeleton_offset != 0 && skeleton_offset == anims_offset;
        if !self.des_skeleton_name_at_anims {
            self.skeleton_name = read_name(skeleton_offset)?;
        }
        self.sib_name = read_name(sib_offset)?;
        self.shared_name_offset = skeleton_offset != 0 && skeleton_offset == sib_offset;
        Ok(())
    }

    fn read_animations(&mut self, br: &mut Reader, anim_count: usize) -> Result<()> {
        let mut sources_by_offset = HashMap::new();
        let mut parts = Vec::new();
        // The last events of animations without groups, when only the start of what follows tells how long they are
        let mut unsized_parameters = Vec::new();
        for i in 0..anim_count {
            let (mut animation, body) = Animation::read(br, self.format, i)?;

            // An animation pointing at an earlier one's body shares it
            match sources_by_offset.get(&body.offset) {
                Some(&source) => animation.shared_body_source = Some(source),
                None => {
                    sources_by_offset.insert(body.offset, i);
                }
            }

            parts.extend(body.parts);
            unsized_parameters.extend(body.unsized_parameters.map(|offset| (i, offset)));
            self.animations.push(animation);
        }

        // SoulsFormats reads up to the next animation's file struct. That is wrong when the next animation shares an
        // earlier body (the struct comes before the parameters, and the file can't be read), and when bodies are
        // interleaved (the next body is taken for parameters, so they grow with every save).
        parts.push(br.length());
        parts.sort_unstable();
        for (i, offset) in unsized_parameters {
            let end = parts[parts.partition_point(|&part| part < offset).min(parts.len() - 1)];
            let bytes = br.get_bytes(offset, count(end.saturating_sub(offset))?)?;
            if let Some(event) = self.animations[i].events.last_mut() {
                event.parameter_bytes = bytes.to_vec();
            }
        }
        Ok(())
    }

    /// For each animation, the one whose body it still shares: the source is still there, doesn't share one itself,
    /// and nothing in the body differs.
    fn shared_bodies(&self) -> Vec<Option<usize>> {
        let mut places = HashMap::new();
        for (i, animation) in self.animations.iter().enumerate() {
            if let Some(read_index) = animation.read_index {
                places.entry(read_index).or_insert(i);
            }
        }
        let source_of = |(i, animation): (usize, &Animation)| {
            let place = *places.get(&animation.shared_body_source?)?;
            let source = &self.animations[place];
            (place != i && source.shared_body_source.is_none() && animation.has_same_body_as(source)).then_some(place)
        };
        self.animations.iter().enumerate().map(source_of).collect()
    }

    fn write_header(&self, bw: &mut Writer) -> Result<()> {
        let format = self.format;
        bw.write_ascii("TAE ", false);
        bw.big_endian = format != TaeFormat::DESR && self.big_endian;
        bw.varint_long = !format.is_short();

        bw.write_bool(format == TaeFormat::DESR || self.big_endian);
        bw.write_u8(0);
        bw.write_u8(0);
        bw.write_u8(if format.is_early() { 0 } else { 0xFF });
        bw.write_i32(match format {
            TaeFormat::DES | TaeFormat::DS1 | TaeFormat::DESR => {
                if self.is_old_demons_souls_format_0x1000a {
                    0x1000A
                } else if self.is_old_demons_souls_format_0x10000 {
                    0x10000
                } else {
                    0x1000B
                }
            }
            TaeFormat::DS3 | TaeFormat::SOTFS => 0x1000C,
            TaeFormat::SDT => 0x1000D,
        });

        bw.reserve_i32("FileSize")?;
        bw.write_varint(if format == TaeFormat::DESR { 0x30 } else { 0x40 });
        bw.write_varint(1);
        bw.write_varint(if format == TaeFormat::DESR { 0x40 } else { 0x50 });
        bw.write_varint(if format.is_early() { 0x70 } else { 0x80 });

        if format != TaeFormat::DESR {
            if !format.is_short() {
                bw.write_varint(self.event_bank);
            } else if self.is_old_demons_souls_format_0x1000a || self.is_old_demons_souls_format_0x10000 {
                bw.write_i32(0);
            } else {
                bw.write_i16(if format == TaeFormat::DES { 0 } else { 2 });
                bw.write_i16(1);
            }
            bw.write_varint(0);
            if format.is_short() {
                bw.write_i64s(&[0; 3]);
            }
        }

        bw.write_bytes(&self.flags);
        // The flags as read; some DES files have both clear, where other games have the first set
        let is_sotfs = format == TaeFormat::SOTFS;
        let (flag_a, flag_b) = self.unk_flags48.unwrap_or((!is_sotfs, is_sotfs));
        bw.write_bool(flag_a);
        bw.write_bool(flag_b);
        bw.write_pattern(6, 0);

        let anim_count = stored_count(self.animations.len())?;
        bw.write_i32(self.id);
        bw.write_i32(anim_count);
        bw.reserve_varint("AnimsOffset")?;
        bw.reserve_varint("AnimGroupsOffset")?;
        bw.write_varint(if format.is_early() { 0x90 } else { 0xA0 });
        bw.write_varint(self.anim_count2_value.unwrap_or(anim_count.into()));
        bw.reserve_varint("FirstAnimOffset")?;
        if format.is_short() {
            bw.write_i32(0);
        }
        bw.write_varint(1);
        bw.write_varint(if format.is_early() { 0x80 } else { 0x90 });
        if format.is_short() {
            bw.write_i64(0);
        }
        bw.write_i32(self.id);
        bw.write_i32(self.id);
        bw.write_varint(if format == TaeFormat::DESR { 0x40 } else { 0x50 });
        bw.write_i64(0);
        bw.write_varint(match format {
            TaeFormat::DES | TaeFormat::DESR => 0xA0,
            TaeFormat::DS1 => 0x98,
            _ => 0xB0,
        });

        if format == TaeFormat::DESR {
            bw.write_varint(0xB0);
            bw.write_i32s(&[0; 4]);
            Ok(())
        } else {
            self.write_names(bw)
        }
    }

    fn write_names(&self, bw: &mut Writer) -> Result<()> {
        let is_des = self.format == TaeFormat::DES;
        let has_zeros = self.format != TaeFormat::SOTFS;
        let has_no_tail = self.no_header_tail
            && self.skeleton_name.is_none()
            && self.sib_name.is_none()
            && !self.animations.is_empty();

        if self.big_endian && has_zeros {
            bw.write_varints(&[0; 2]);
        }
        bw.reserve_varint("SkeletonName")?;
        bw.reserve_varint("SibName")?;
        if !self.big_endian && has_zeros && !has_no_tail {
            bw.write_varints(&[0; 2]);
        }

        // DES aligns the names, and the anims table after them, to 0x10
        if is_des {
            bw.pad(0x10)?;
        }
        let write_name = |bw: &mut Writer, name: &str| -> Result<()> {
            if !name.is_empty() {
                bw.write_utf16(name, true);
                if bw.varint_long || is_des {
                    bw.pad(0x10)?;
                }
            }
            Ok(())
        };

        let skeleton_offset = bw.position();
        match &self.skeleton_name {
            Some(name) => {
                bw.fill_varint("SkeletonName", skeleton_offset)?;
                write_name(bw, name)?;
            }
            // The anims table comes next, at this position
            None if is_des && self.des_skeleton_name_at_anims => bw.fill_varint("SkeletonName", skeleton_offset)?,
            None => bw.fill_varint("SkeletonName", 0)?,
        }
        match &self.sib_name {
            Some(name) if self.shared_name_offset && !name.is_empty() && self.sib_name == self.skeleton_name => {
                bw.fill_varint("SibName", skeleton_offset)
            }
            Some(name) => {
                bw.fill_varint("SibName", bw.position())?;
                write_name(bw, name)?;
                Ok(())
            }
            None => bw.fill_varint("SibName", 0),
        }
    }

    /// Writes the runs of consecutive animation IDs. Reading skips them.
    fn write_anim_groups(&self, bw: &mut Writer, anim_offsets: &[i64]) -> Result<()> {
        bw.fill_varint("AnimGroupsOffset", bw.position())?;
        bw.reserve_varint("AnimGroupsCount")?;
        bw.reserve_varint("AnimGroupsOffset")?;
        if self.format == TaeFormat::DES {
            bw.pad(0x10)?;
        }

        let group_start = bw.position();
        let mut group_count = 0;
        let mut first_index = 0;
        for group in self.animations.chunk_by(|a, b| a.id.checked_add(1) == Some(b.id)) {
            bw.write_i32(group[0].id as i32);
            bw.write_i32(group[group.len() - 1].id as i32);
            bw.write_varint(anim_offsets[first_index]);
            if self.format == TaeFormat::DES {
                bw.pad(0x10)?;
            }
            group_count += 1;
            first_index += group.len();
        }
        bw.fill_varint("AnimGroupsCount", group_count)?;
        bw.fill_varint("AnimGroupsOffset", if group_count == 0 { 0 } else { group_start })
    }
}

impl SoulsFile for Tae {
    fn matches(br: &mut Reader) -> Result<bool> {
        has_magic(br, &["TAE "])
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.varint_long = false;
        br.assert_ascii(&["TAE "])?;
        let mut big_endian = br.assert_u8(&[0, 1])? == 1;
        br.assert_u8(&[0])?;
        br.assert_u8(&[0])?;
        let mut is_64_bit = br.assert_u8(&[0, 0xFF])? == 0xFF;
        // Demon's Souls Remastered says it is big-endian and 32-bit, but it is neither
        let is_desr = br.get_u8(0x10)? == 0x30;
        if is_desr {
            big_endian = false;
            is_64_bit = true;
        }
        br.big_endian = big_endian;
        br.varint_long = is_64_bit;

        // 0x1000A: DeS cut characters
        // 0x1000B: DeS, DS1(R)
        // 0x1000C: DS2, DS2 SOTFS, BB, DS3
        // 0x1000D: SDT, ER
        let version = br.assert_i32(&[0x10000, 0x1000A, 0x1000B, 0x1000C, 0x1000D])?;
        let mut format = match version {
            0x10000 | 0x1000A..=0x1000D if is_desr => TaeFormat::DESR,
            0x1000D => TaeFormat::SDT,
            0x1000C if is_64_bit => TaeFormat::DS3,
            0x1000C => {
                return Err(Error::unsupported(
                    "Dark Souls II 32-Bit original release not supported. Only Scholar of the First Sin.",
                ))
            }
            0x10000 | 0x1000A | 0x1000B if !is_64_bit => TaeFormat::DS1,
            _ => {
                return Err(Error::invalid_data(format!(
                    "Invalid combination of TAE header values: IsBigEndian={big_endian}, Is64Bit={is_64_bit}, \
                     Version={version}"
                )))
            }
        };
        let mut tae = Self::new(format);
        tae.big_endian = big_endian;
        // Only the formats up to DS1 write a version of these
        tae.is_old_demons_souls_format_0x1000a = version == 0x1000A;
        tae.is_old_demons_souls_format_0x10000 = version == 0x10000;

        br.read_i32()?; // File size
        br.assert_varint(&[if is_desr { 0x30 } else { 0x40 }])?;
        br.assert_varint(&[1])?;
        br.assert_varint(&[if is_desr { 0x40 } else { 0x50 }])?;
        br.assert_varint(&[if is_64_bit && !is_desr { 0x80 } else { 0x70 }])?;

        if !is_desr {
            if format != TaeFormat::DS1 {
                tae.event_bank = br.read_varint()?;
            } else if version != 0x1000B {
                br.assert_i16(&[0])?;
                br.assert_i16(&[0])?;
                format = TaeFormat::DES;
            } else {
                if br.assert_i16(&[0, 1, 2])? == 0 {
                    format = TaeFormat::DES;
                }
                tae.has_error_and_needs_resave = br.assert_i16(&[0, 1])? == 0;
            }
            br.assert_varint(&[0])?;
            if format.is_short() {
                for _ in 0..3 {
                    br.assert_i64(&[0])?;
                }
            }
        }

        tae.flags.copy_from_slice(br.read_bytes(8)?);
        let (flag_a, flag_b) = (br.read_bool()?, br.read_bool()?);
        tae.unk_flags48 = Some((flag_a, flag_b));
        if version == 0x1000C {
            if flag_a == flag_b {
                return Err(Error::invalid_data("Invalid unknown flags at 0x48."));
            }
            if flag_b {
                format = TaeFormat::SOTFS;
            }
        }
        tae.format = format;
        // One by one, since only a pattern has to match when asserts are ignored
        for _ in 0..6 {
            br.assert_u8(&[0])?;
        }

        tae.id = br.read_i32()?;
        let anim_count = br.read_i32()?;
        let anims_offset = br.read_varint()?;
        br.read_varint()?; // Anim groups offset
        br.assert_varint(&[if format.is_early() { 0x90 } else { 0xA0 }])?;
        tae.anim_count2_value = Some(br.read_varint()?).filter(|&c| c != i64::from(anim_count));
        tae.no_first_anim_offset = br.read_varint()? == 0;
        if format.is_short() {
            br.assert_i32(&[0])?;
        }
        br.assert_varint(&[1])?;
        br.assert_varint(&[if format.is_early() { 0x80 } else { 0x90 }])?;
        if format.is_short() {
            br.assert_i64(&[0])?;
        }
        br.assert_i32(&[tae.id])?;
        br.assert_i32(&[tae.id])?;
        br.assert_varint(&[if is_desr { 0x40 } else { 0x50 }])?;
        br.assert_i64(&[0])?;
        br.assert_varint(&[match format {
            TaeFormat::DES | TaeFormat::DESR => 0xA0,
            TaeFormat::DS1 => 0x98,
            _ => 0xB0,
        }])?;

        let anim_count = count(anim_count)?;
        if is_desr {
            br.assert_varint(&[0xB0])?;
            br.assert_i32(&[0])?;
            br.assert_i32(&[0])?;
        } else {
            tae.read_names(br, anim_count, anims_offset)?;
        }

        br.set_position(anims_offset);
        tae.read_animations(br, anim_count)?;
        Ok(tae)
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        self.write_header(bw)?;

        let mut anim_offsets = Vec::with_capacity(self.animations.len());
        bw.fill_varint("AnimsOffset", if self.animations.is_empty() { 0 } else { bw.position() })?;
        for (i, animation) in self.animations.iter().enumerate() {
            anim_offsets.push(bw.position());
            animation.write_header(bw, i, self.format)?;
        }
        self.write_anim_groups(bw, &anim_offsets)?;

        // Some DES files have no block of anim bodies: each body comes right before its own data, and the first anim
        // offset is 0 (with the second anim count 0 too)
        let bodies_interleaved = self.no_first_anim_offset;
        let shared_bodies = if bodies_interleaved { vec![None; self.animations.len()] } else { self.shared_bodies() };

        if bodies_interleaved || self.animations.is_empty() {
            bw.fill_varint("FirstAnimOffset", 0)?;
        } else {
            bw.fill_varint("FirstAnimOffset", bw.position())?;
            let mut body_positions = vec![0; self.animations.len()];
            for (i, animation) in self.animations.iter().enumerate() {
                if shared_bodies[i].is_none() {
                    body_positions[i] = bw.position();
                    animation.write_body(bw, i, self.format)?;
                }
            }
            for (i, source) in shared_bodies.iter().enumerate() {
                if let Some(source) = source {
                    bw.fill_varint(format!("AnimationOffset{i}"), body_positions[*source])?;
                }
            }
        }

        for (i, animation) in self.animations.iter().enumerate() {
            // The body and data of these are the other animation's
            if shared_bodies[i].is_some() {
                continue;
            }
            if bodies_interleaved {
                animation.write_body(bw, i, self.format)?;
            }
            animation.write_data(bw, i, self.format)?;
        }

        bw.fill_i32("FileSize", bw.position() as i32)
    }
}
