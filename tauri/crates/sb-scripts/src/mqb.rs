//! MQB (MovieSequencer Binary): cutscenes, from at least Armored Core V onwards. Extension: .mqb

use crate::util::{count, has_magic, stored_count, ReadLimit};
use sb_io::{Color, Error, Reader, Result, SoulsFile, Vector2, Vector3, Vector4, Writer};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A cutscene: the resources in it, and what happens to them in each cut.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mqb {
    pub big_endian: bool,
    pub version: MqbVersion,
    pub name: String,
    pub framerate: f32,
    pub resources: Vec<Resource>,
    pub cuts: Vec<Cut>,
    pub resource_directory: String,
    /// Empty timeline records after the last cut's timelines that no cut counts or refers to, which a few DS3 files
    /// have. The game can't see them; they are kept so that the file is written back the same.
    pub unused_timeline_slots: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MqbVersion {
    DarkSouls2 = 0x94,
    DarkSouls2Scholar = 0xCA,
    Bloodborne = 0xCB,
    /// Also used by Sekiro, Elden Ring and Armored Core VI.
    DarkSouls3 = 0xCC,
    /// Same layout as `DarkSouls3`.
    Nightreign = 0xCD,
}

/// A model, camera, sound or other thing that the events act on.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Resource {
    pub name: String,
    /// Index of the owning resource, or -1. An actor or camera is owned by the HKT whose skeleton animates it.
    pub parent_index: i32,
    /// What kind of resource this is, which decides the parameters its events take. For example 1 model, 3 camera,
    /// 27 subtitle, 103 SFX, 135 sound, 243 point light, 265 offset (.sib), 266 animation (.HKT).
    pub r#type: i32,
    pub parameters: Vec<Parameter>,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Cut {
    pub name: String,
    pub unk44: i32,
    /// In frames.
    pub duration: i32,
    /// Each timeline's `parent_index` is an index into this list.
    pub timelines: Vec<Timeline>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    pub events: Vec<Event>,
    pub parameters: Vec<Parameter>,
    /// Index of the parent timeline in the same cut, or -1 for a root. The parent is usually earlier in the list. The
    /// tree goes offset.sib, HKT, actors and camera, effects attached to them.
    pub parent_index: i32,
}

/// The file also has the index of an event's timeline and of that timeline's parent. They are written from the
/// timelines, so ones that disagree are lost.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: i32,
    pub resource_index: i32,
    pub start_frame: i32,
    /// In frames.
    pub duration: i32,
    pub unk14: i32,
    pub unk18: i32,
    pub unk1c: i32,
    /// 0 or 1.
    pub unk20: i32,
    pub parameters: Vec<Parameter>,
    pub transforms: Vec<Transform>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    pub frame: f32,
    pub translation: Vector3,
    pub unk10: Vector3,
    pub unk1c: Vector3,
    pub rotation: Vector3,
    pub unk34: Vector3,
    pub unk40: Vector3,
    pub scale: Vector3,
    pub unk58: Vector3,
    pub unk64: Vector3,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Parameter {
    pub name: String,
    /// The number of members of the value: 2 to 4 for vectors, 3 for `Color` and 4 for `IntColor`, or it can't be
    /// written. Other values have any number here.
    pub member_count: i32,
    pub value: ParameterValue,
    /// How the value changes over time.
    pub sequences: Vec<Sequence>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ParameterValue {
    Bool(bool),
    SByte(i8),
    Byte(u8),
    Short(i16),
    Int(i32),
    UInt(u32),
    Float(f32),
    String(String),
    /// The length must be a multiple of 4.
    Custom(Vec<u8>),
    /// Stored as three bytes; the alpha isn't stored.
    Color(Color),
    /// Stored as four 32-bit numbers.
    IntColor(Color),
    Vector2(Vector2),
    Vector3(Vector3),
    Vector4(Vector4),
}

/// The type of a value, as the file numbers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DataType {
    Bool = 1,
    SByte = 2,
    Byte = 3,
    Short = 4,
    Int = 6,
    UInt = 7,
    Float = 8,
    String = 10,
    Custom = 11,
    Color = 13,
    IntColor = 17,
    Vector = 18,
}

/// The keyframes of one member of a parameter's value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sequence {
    /// The type of the points: `Byte`, `UInt` or `Float`.
    pub value_type: DataType,
    /// Points of type 2 have two more values. Type 0 is only in ER's s35_00_0000.mqb, and seems the same as 1.
    pub point_type: i32,
    /// Offset of the member in the value, in bytes.
    pub value_index: i32,
    pub points: Vec<Point>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Point {
    /// Of the sequence's type.
    pub value: PointValue,
    pub unk08: i32,
    /// Only stored for point type 2.
    pub unk10: f32,
    /// Only stored for point type 2.
    pub unk14: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PointValue {
    Byte(u8),
    UInt(u32),
    Float(f32),
}

impl TryFrom<u32> for MqbVersion {
    type Error = Error;

    fn try_from(value: u32) -> Result<Self> {
        Ok(match value {
            0x94 => Self::DarkSouls2,
            0xCA => Self::DarkSouls2Scholar,
            0xCB => Self::Bloodborne,
            0xCC => Self::DarkSouls3,
            0xCD => Self::Nightreign,
            _ => return Err(Error::invalid_data(format!("Unknown MQB version: 0x{value:X}"))),
        })
    }
}

impl MqbVersion {
    fn header_size(self) -> i32 {
        match self {
            Self::DarkSouls2 => 0x14,
            Self::DarkSouls2Scholar => 0x28,
            Self::Bloodborne => 0x20,
            Self::DarkSouls3 | Self::Nightreign => 0x24,
        }
    }

    fn is_64_bit(self) -> bool {
        self == Self::DarkSouls2Scholar
    }

    fn timeline_size(self) -> i64 {
        if self.is_64_bit() {
            0x20
        } else {
            0x14
        }
    }
}

impl TryFrom<u32> for DataType {
    type Error = Error;

    fn try_from(value: u32) -> Result<Self> {
        Ok(match value {
            1 => Self::Bool,
            2 => Self::SByte,
            3 => Self::Byte,
            4 => Self::Short,
            6 => Self::Int,
            7 => Self::UInt,
            8 => Self::Float,
            10 => Self::String,
            11 => Self::Custom,
            13 => Self::Color,
            17 => Self::IntColor,
            18 => Self::Vector,
            _ => return Err(Error::invalid_data(format!("Unknown MQB data type: {value}"))),
        })
    }
}

impl ParameterValue {
    pub fn data_type(&self) -> DataType {
        match self {
            Self::Bool(_) => DataType::Bool,
            Self::SByte(_) => DataType::SByte,
            Self::Byte(_) => DataType::Byte,
            Self::Short(_) => DataType::Short,
            Self::Int(_) => DataType::Int,
            Self::UInt(_) => DataType::UInt,
            Self::Float(_) => DataType::Float,
            Self::String(_) => DataType::String,
            Self::Custom(_) => DataType::Custom,
            Self::Color(_) => DataType::Color,
            Self::IntColor(_) => DataType::IntColor,
            Self::Vector2(_) | Self::Vector3(_) | Self::Vector4(_) => DataType::Vector,
        }
    }
}

impl Default for Transform {
    fn default() -> Self {
        let zero = Vector3::default();
        Self {
            frame: 0.0,
            translation: zero,
            unk10: zero,
            unk1c: zero,
            rotation: zero,
            unk34: zero,
            unk40: zero,
            scale: Vector3::new(1.0, 1.0, 1.0),
            unk58: zero,
            unk64: zero,
        }
    }
}

impl Default for Parameter {
    fn default() -> Self {
        Self { name: String::new(), member_count: 0, value: ParameterValue::Int(0), sequences: Vec::new() }
    }
}

impl Default for Sequence {
    fn default() -> Self {
        Self { value_type: DataType::Byte, point_type: 1, value_index: 0, points: Vec::new() }
    }
}

impl Default for Point {
    fn default() -> Self {
        Self { value: PointValue::Byte(0), unk08: 0, unk10: 0.0, unk14: 0.0 }
    }
}

impl Mqb {
    pub fn new(version: MqbVersion) -> Self {
        Self {
            big_endian: false,
            version,
            name: String::new(),
            framerate: 0.0,
            resources: Vec::new(),
            cuts: Vec::new(),
            resource_directory: String::new(),
            unused_timeline_slots: 0,
        }
    }
}

const NAME_SIZE: usize = 0x40;

fn assert_zeros(br: &mut Reader, count: usize) -> Result<()> {
    (0..count).try_for_each(|_| br.assert_i32(&[0]).map(drop))
}

fn read_list<T>(br: &mut Reader, count: usize, mut read: impl FnMut(&mut Reader) -> Result<T>) -> Result<Vec<T>> {
    (0..count).map(|_| read(br)).collect()
}

fn read_parameters(br: &mut Reader, count: usize, limit: &mut ReadLimit) -> Result<Vec<Parameter>> {
    read_list(br, count, |br| Parameter::read(br, limit))
}

impl SoulsFile for Mqb {
    fn matches(br: &mut Reader) -> Result<bool> {
        has_magic(br, &["MQB "])
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.assert_ascii(&["MQB "])?;
        let big_endian = br.assert_i8(&[0, -1])? == -1;
        br.big_endian = big_endian;
        br.assert_u8(&[0])?;
        let long_format = br.assert_i8(&[0, -1])?;
        br.assert_u8(&[0])?;
        let version = MqbVersion::try_from(br.read_u32()?)?;
        let header_size = br.read_i32()?;

        // Other values only get here without asserts, and are accepted then
        if long_format == if version.is_64_bit() { 0 } else { -1 } {
            return Err(Error::invalid_data(format!("Unexpected long format {long_format} for {version:?}")));
        }
        if header_size != version.header_size() {
            return Err(Error::invalid_data(format!("Unexpected header size 0x{header_size:X} for {version:?}")));
        }

        br.varint_long = version.is_64_bit();
        let resource_paths_offset = br.read_varint()?;
        match version {
            MqbVersion::DarkSouls2 => {}
            MqbVersion::DarkSouls2Scholar => assert_zeros(br, 4)?,
            MqbVersion::Bloodborne | MqbVersion::DarkSouls3 | MqbVersion::Nightreign => {
                br.assert_i32(&[1])?;
                assert_zeros(br, if version == MqbVersion::Bloodborne { 2 } else { 3 })?;
            }
        }

        let name = br.read_fix_str_w(NAME_SIZE)?;
        let framerate = br.read_f32()?;
        let resource_count = count(br.read_i32()?)?;
        let cut_count = count(br.read_i32()?)?;
        br.read_i32()?; // Unknown; SoulsFormats doesn't keep it and writes 0
        assert_zeros(br, 4)?;

        let limit = &mut ReadLimit::new(br);
        let mut resources = Vec::new();
        for i in 0..resource_count {
            resources.push(Resource::read(br, i, limit)?);
        }
        let mut slots = TimelineSlots { timelines_end: i64::MIN, parameters_start: i64::MAX };
        let cuts = read_list(br, cut_count, |br| Cut::read(br, version, &mut slots, limit))?;
        let unused_timeline_slots = slots.count_unused(br, version)?;

        br.set_position(resource_paths_offset);
        let resource_path_offsets = br.read_varints(resource_count)?;
        let resource_directory = br.read_utf16()?;
        for (resource, offset) in resources.iter_mut().zip(resource_path_offsets) {
            if offset != 0 {
                resource.path = Some(limit.at(br, offset, |br, _| br.read_utf16())?);
            }
        }
        Ok(Self { big_endian, version, name, framerate, resources, cuts, resource_directory, unused_timeline_slots })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let version = self.version;
        bw.big_endian = self.big_endian;
        bw.varint_long = version.is_64_bit();

        bw.write_ascii("MQB ", false);
        bw.write_i8(if self.big_endian { -1 } else { 0 });
        bw.write_u8(0);
        bw.write_i8(if version.is_64_bit() { -1 } else { 0 });
        bw.write_u8(0);
        bw.write_u32(version as u32);
        bw.write_i32(version.header_size());

        bw.reserve_varint("ResourcePathsOffset")?;
        match version {
            MqbVersion::DarkSouls2 => {}
            MqbVersion::DarkSouls2Scholar => bw.write_i32s(&[0; 4]),
            MqbVersion::Bloodborne => bw.write_i32s(&[1, 0, 0]),
            MqbVersion::DarkSouls3 | MqbVersion::Nightreign => bw.write_i32s(&[1, 0, 0, 0]),
        }

        bw.write_fix_str_w(&self.name, NAME_SIZE, 0);
        bw.write_f32(self.framerate);
        bw.write_i32(stored_count(self.resources.len())?);
        bw.write_i32(stored_count(self.cuts.len())?);
        bw.write_i32s(&[0; 5]);

        let mut parameters = ParameterList::default();
        for (i, resource) in self.resources.iter().enumerate() {
            resource.write(bw, i, &mut parameters)?;
        }

        // In the order of the timelines
        let mut event_offsets = Vec::new();
        for (i, cut) in self.cuts.iter().enumerate() {
            cut.write(bw, version, i, &mut event_offsets, &mut parameters)?;
        }

        let timelines = || {
            self.cuts.iter().enumerate().flat_map(|(cut, c)| {
                c.timelines.iter().enumerate().map(move |(i, timeline)| (format!("[{cut}:{i}]"), timeline))
            })
        };
        for (i, cut) in self.cuts.iter().enumerate() {
            bw.fill_varint(format!("TimelinesOffset{i}"), bw.position())?;
            for (j, timeline) in cut.timelines.iter().enumerate() {
                timeline.write(bw, version, &format!("[{i}:{j}]"))?;
            }
        }
        self.write_unused_timeline_slots(bw)?;
        for (key, timeline) in timelines() {
            bw.fill_varint(format!("TimelineParametersOffset{key}"), bw.position())?;
            parameters.write(bw, &timeline.parameters)?;
        }
        let mut event_offsets = event_offsets.into_iter();
        for (key, timeline) in timelines() {
            bw.fill_varint(format!("EventOffsetsOffset{key}"), bw.position())?;
            event_offsets.by_ref().take(timeline.events.len()).for_each(|offset| bw.write_varint(offset));
        }

        bw.fill_varint("ResourcePathsOffset", bw.position())?;
        for i in 0..self.resources.len() {
            bw.reserve_varint(format!("ResourcePathOffset{i}"))?;
        }
        bw.write_utf16(&self.resource_directory, true);
        for (i, resource) in self.resources.iter().enumerate() {
            let offset = if resource.path.is_some() { bw.position() } else { 0 };
            bw.fill_varint(format!("ResourcePathOffset{i}"), offset)?;
            if let Some(path) = &resource.path {
                bw.write_utf16(path, true);
            }
        }
        // The files of the games have these two bytes before the padding
        if version >= MqbVersion::Bloodborne {
            bw.write_i16(0);
            bw.pad(4)?;
        }

        parameters.write_sequences(bw)
    }
}

impl Mqb {
    fn write_unused_timeline_slots(&self, bw: &mut Writer) -> Result<()> {
        // Their event offsets point to where the timeline parameters start, right after them
        let size = i64::try_from(self.unused_timeline_slots)
            .ok()
            .and_then(|slots| slots.checked_mul(self.version.timeline_size()))
            .filter(|&size| size <= i32::MAX.into())
            .ok_or_else(|| Error::invalid_operation("There are too many unused timeline slots"))?;
        let parameters_start = bw.position() + size;
        for _ in 0..self.unused_timeline_slots {
            write_timeline(bw, self.version, parameters_start, 0, 0);
            bw.write_i32s(&[0, 0]);
        }
        Ok(())
    }
}

/// The part of a timeline record before its parameter count.
fn write_timeline(bw: &mut Writer, version: MqbVersion, event_offsets: i64, event_count: i32, parameters: i64) {
    bw.write_varint(event_offsets);
    bw.write_i32(event_count);
    if version.is_64_bit() {
        bw.write_i32(0);
    }
    bw.write_varint(parameters);
}

/// Where the timelines of all cuts end and their parameters start, to find unused records between them.
struct TimelineSlots {
    timelines_end: i64,
    parameters_start: i64,
}

impl TimelineSlots {
    fn count_unused(&self, br: &mut Reader, version: MqbVersion) -> Result<usize> {
        let &Self { timelines_end, parameters_start } = self;
        // Without any timelines the end is the minimum, and there are no parameters
        if timelines_end == i64::MIN || parameters_start <= timelines_end {
            return Ok(0);
        }
        let gap = parameters_start.saturating_sub(timelines_end);
        let size = version.timeline_size();
        if gap % size != 0 {
            return Err(Error::invalid_data(format!(
                "Unexpected 0x{gap:X} bytes between the timelines and their parameters"
            )));
        }
        br.at(timelines_end, |br| {
            for _ in 0..gap / size {
                br.assert_varint(&[parameters_start])?; // Event offsets offset
                br.assert_i32(&[0])?; // Event count
                if version.is_64_bit() {
                    br.assert_i32(&[0])?;
                }
                br.assert_varint(&[0])?; // Parameters offset
                assert_zeros(br, 2)?; // Parameter count, parent timeline
            }
            Ok(())
        })?;
        Ok((gap / size) as usize)
    }
}

impl Resource {
    fn read(br: &mut Reader, index: usize, limit: &mut ReadLimit) -> Result<Self> {
        let name = br.read_fix_str_w(NAME_SIZE)?;
        let parent_index = br.read_i32()?;
        br.assert_i32(&[stored_count(index)?])?;
        let r#type = br.read_i32()?;
        let parameter_count = count(br.read_i32()?)?;
        let parameters = read_parameters(br, parameter_count, limit)?;
        Ok(Self { name, parent_index, r#type, parameters, path: None })
    }

    fn write<'a>(&'a self, bw: &mut Writer, index: usize, parameters: &mut ParameterList<'a>) -> Result<()> {
        bw.write_fix_str_w(&self.name, NAME_SIZE, 0);
        bw.write_i32s(&[self.parent_index, stored_count(index)?, self.r#type, stored_count(self.parameters.len())?]);
        parameters.write(bw, &self.parameters)
    }
}

impl Cut {
    fn read(br: &mut Reader, version: MqbVersion, slots: &mut TimelineSlots, limit: &mut ReadLimit) -> Result<Self> {
        let name = br.read_fix_str_w(NAME_SIZE)?;
        let event_count = count(br.read_i32()?)?;
        let unk44 = br.read_i32()?;
        let duration = br.read_i32()?;
        br.assert_i32(&[0])?;

        let timeline_count = count(br.read_i32()?)?;
        if version.is_64_bit() {
            br.assert_i32(&[0])?;
        }
        let timelines_offset = br.read_varint()?;
        if !version.is_64_bit() {
            br.assert_i64(&[0])?;
        }

        // Events that no timeline refers to are dropped, as in SoulsFormats
        let mut events_by_offset = HashMap::new();
        for _ in 0..event_count {
            events_by_offset.insert(br.position(), Event::read(br, limit)?);
        }
        let timelines = limit.at(br, timelines_offset, |br, limit| {
            read_list(br, timeline_count, |br| Timeline::read(br, version, &mut events_by_offset, slots, limit))
        })?;
        if !timelines.is_empty() {
            // The position of the last one can't be far beyond the data, so this doesn't overflow
            let end = timelines_offset.saturating_add(timelines.len() as i64 * version.timeline_size());
            slots.timelines_end = slots.timelines_end.max(end);
        }
        Ok(Self { name, unk44, duration, timelines })
    }

    fn write<'a>(
        &'a self,
        bw: &mut Writer,
        version: MqbVersion,
        index: usize,
        event_offsets: &mut Vec<i64>,
        parameters: &mut ParameterList<'a>,
    ) -> Result<()> {
        bw.write_fix_str_w(&self.name, NAME_SIZE, 0);
        bw.write_i32(stored_count(self.timelines.iter().map(|timeline| timeline.events.len()).sum())?);
        bw.write_i32s(&[self.unk44, self.duration, 0]);

        bw.write_i32(stored_count(self.timelines.len())?);
        if version.is_64_bit() {
            bw.write_i32(0);
        }
        bw.reserve_varint(format!("TimelinesOffset{index}"))?;
        if !version.is_64_bit() {
            bw.write_i64(0);
        }

        for (i, timeline) in self.timelines.iter().enumerate() {
            for event in &timeline.events {
                event_offsets.push(bw.position());
                event.write(bw, stored_count(i)?, timeline.parent_index, parameters)?;
            }
        }
        Ok(())
    }
}

impl Timeline {
    fn read(
        br: &mut Reader,
        version: MqbVersion,
        events_by_offset: &mut HashMap<i64, Event>,
        slots: &mut TimelineSlots,
        limit: &mut ReadLimit,
    ) -> Result<Self> {
        let event_offsets_offset = br.read_varint()?;
        let event_count = count(br.read_i32()?)?;
        if version.is_64_bit() {
            br.assert_i32(&[0])?;
        }
        let parameters_offset = br.read_varint()?;
        let parameter_count = count(br.read_i32()?)?;
        let parent_index = br.read_i32()?;
        slots.parameters_start = slots.parameters_start.min(parameters_offset);

        let event_offsets = br.get_varints(event_offsets_offset, event_count)?;
        let take_event = |offset| {
            events_by_offset
                .remove(&offset)
                .ok_or_else(|| Error::invalid_data(format!("No event at 0x{offset:X}, or it is in two timelines")))
        };
        let events = event_offsets.into_iter().map(take_event).collect::<Result<_>>()?;
        let parameters = limit.at(br, parameters_offset, |br, limit| read_parameters(br, parameter_count, limit))?;
        Ok(Self { events, parameters, parent_index })
    }

    fn write(&self, bw: &mut Writer, version: MqbVersion, key: &str) -> Result<()> {
        bw.reserve_varint(format!("EventOffsetsOffset{key}"))?;
        bw.write_i32(stored_count(self.events.len())?);
        if version.is_64_bit() {
            bw.write_i32(0);
        }
        bw.reserve_varint(format!("TimelineParametersOffset{key}"))?;
        bw.write_i32(stored_count(self.parameters.len())?);
        bw.write_i32(self.parent_index);
        Ok(())
    }
}

impl Event {
    fn read(br: &mut Reader, limit: &mut ReadLimit) -> Result<Self> {
        let id = br.read_i32()?;
        let resource_index = br.read_i32()?;
        br.read_i32()?; // Timeline index
        let start_frame = br.read_i32()?;
        let duration = br.read_i32()?;
        let unk14 = br.read_i32()?;
        let unk18 = br.read_i32()?;
        let unk1c = br.read_i32()?;
        let unk20 = br.assert_i32(&[0, 1])?;
        let parameter_count = count(br.read_i32()?)?;
        br.read_i32()?; // Parent timeline index
        br.assert_i32(&[0])?;
        let parameters = read_parameters(br, parameter_count, limit)?;

        br.assert_i32(&[0])?;
        let transform_count = count(br.read_i32()?)?;
        assert_zeros(br, 6)?;
        let transforms = read_list(br, transform_count, Transform::read)?;
        Ok(Self { id, resource_index, start_frame, duration, unk14, unk18, unk1c, unk20, parameters, transforms })
    }

    fn write<'a>(
        &'a self,
        bw: &mut Writer,
        timeline_index: i32,
        parent_timeline_index: i32,
        parameters: &mut ParameterList<'a>,
    ) -> Result<()> {
        bw.write_i32s(&[self.id, self.resource_index, timeline_index, self.start_frame, self.duration]);
        bw.write_i32s(&[self.unk14, self.unk18, self.unk1c, self.unk20]);
        bw.write_i32s(&[stored_count(self.parameters.len())?, parent_timeline_index, 0]);
        parameters.write(bw, &self.parameters)?;

        bw.write_i32s(&[0, stored_count(self.transforms.len())?, 0, 0, 0, 0, 0, 0]);
        self.transforms.iter().for_each(|transform| transform.write(bw));
        Ok(())
    }
}

impl Transform {
    fn read(br: &mut Reader) -> Result<Self> {
        Ok(Self {
            frame: br.read_f32()?,
            translation: br.read_vector3()?,
            unk10: br.read_vector3()?,
            unk1c: br.read_vector3()?,
            rotation: br.read_vector3()?,
            unk34: br.read_vector3()?,
            unk40: br.read_vector3()?,
            scale: br.read_vector3()?,
            unk58: br.read_vector3()?,
            unk64: br.read_vector3()?,
        })
    }

    fn write(&self, bw: &mut Writer) {
        bw.write_f32(self.frame);
        for vector in [self.translation, self.unk10, self.unk1c, self.rotation, self.unk34, self.unk40] {
            bw.write_vector3(vector);
        }
        for vector in [self.scale, self.unk58, self.unk64] {
            bw.write_vector3(vector);
        }
    }
}

impl Parameter {
    fn read(br: &mut Reader, limit: &mut ReadLimit) -> Result<Self> {
        let name = br.read_fix_str_w(NAME_SIZE)?;
        let data_type = DataType::try_from(br.read_u32()?)?;
        let member_count = br.read_i32()?;

        // What the sequences count their value indexes from
        let mut value_offset = br.position();
        // The types that aren't stored here have the length of their value here, with padding
        let mut length = 0;
        let small_value = match data_type {
            DataType::Bool => Some(ParameterValue::Bool(br.read_bool()?)),
            DataType::SByte => Some(ParameterValue::SByte(br.read_i8()?)),
            DataType::Byte => Some(ParameterValue::Byte(br.read_u8()?)),
            DataType::Short => Some(ParameterValue::Short(br.read_i16()?)),
            DataType::Int => Some(ParameterValue::Int(br.read_i32()?)),
            DataType::UInt => Some(ParameterValue::UInt(br.read_u32()?)),
            DataType::Float => Some(ParameterValue::Float(br.read_f32()?)),
            _ => {
                length = br.read_i32()?;
                None
            }
        };
        match data_type {
            DataType::Bool | DataType::SByte | DataType::Byte => {
                br.assert_u8(&[0])?;
                br.assert_i16(&[0])?;
            }
            DataType::Short => drop(br.assert_i16(&[0])?),
            _ => {}
        }

        br.assert_i32(&[0])?;
        let sequences_offset = br.read_i32()?;
        let sequence_count = count(br.read_i32()?)?;
        assert_zeros(br, 2)?;

        let value = match small_value {
            Some(value) => value,
            None => {
                // The position of the length, for strings and custom data
                if !matches!(data_type, DataType::String | DataType::Custom) {
                    value_offset = br.position();
                }
                Self::read_large_value(br, data_type, member_count, length)?
            }
        };
        let mut sequences = Vec::new();
        if sequence_count > 0 {
            sequences = limit.at(br, sequences_offset.into(), |br, limit| {
                read_list(br, sequence_count, |br| Sequence::read(br, value_offset as i32, limit))
            })?;
        }
        Ok(Self { name, member_count, value, sequences })
    }

    fn read_large_value(br: &mut Reader, data_type: DataType, members: i32, length: i32) -> Result<ParameterValue> {
        let unexpected =
            || Error::invalid_data(format!("Unexpected {data_type:?}: {members} members, length {length}"));
        let value = match data_type {
            DataType::String => {
                if length == 0 || length % 0x10 != 0 {
                    return Err(unexpected());
                }
                ParameterValue::String(br.read_fix_str_w(count(length)?)?)
            }
            DataType::Custom => {
                if length % 4 != 0 {
                    return Err(unexpected());
                }
                ParameterValue::Custom(br.read_bytes(count(length)?)?.to_vec())
            }
            DataType::Color => {
                if (members, length) != (3, 4) {
                    return Err(unexpected());
                }
                let color = Color { r: br.read_u8()?, g: br.read_u8()?, b: br.read_u8()?, a: 255 };
                br.assert_u8(&[0])?;
                ParameterValue::Color(color)
            }
            DataType::IntColor => {
                if (members, length) != (4, 20) {
                    return Err(unexpected());
                }
                let mut channel = || {
                    let value = br.read_i32()?;
                    u8::try_from(value).map_err(|_| Error::invalid_data(format!("Not a color channel: {value}")))
                };
                let color = Color { r: channel()?, g: channel()?, b: channel()?, a: channel()? };
                br.assert_i32(&[0])?;
                ParameterValue::IntColor(color)
            }
            _ => {
                let vector = match (members, length) {
                    (2, 12) => ParameterValue::Vector2(br.read_vector2()?),
                    (3, 16) => ParameterValue::Vector3(br.read_vector3()?),
                    (4, 20) => ParameterValue::Vector4(br.read_vector4()?),
                    _ => return Err(unexpected()),
                };
                br.assert_i32(&[0])?;
                vector
            }
        };
        Ok(value)
    }

    /// Returns the offset of the value.
    fn write(&self, bw: &mut Writer, index: usize) -> Result<i64> {
        bw.write_fix_str_w(&self.name, NAME_SIZE, 0);
        bw.write_u32(self.value.data_type() as u32);
        bw.write_i32(self.member_count);

        let expected_members = match &self.value {
            ParameterValue::Color(_) | ParameterValue::Vector3(_) => 3,
            ParameterValue::IntColor(_) | ParameterValue::Vector4(_) => 4,
            ParameterValue::Vector2(_) => 2,
            _ => self.member_count,
        };
        if self.member_count != expected_members {
            return Err(Error::invalid_operation(format!(
                "{:?} has {} members, but its value has {expected_members}",
                self.name, self.member_count
            )));
        }

        let mut value_offset = bw.position();
        let mut string_size = 0;
        match &self.value {
            &ParameterValue::Bool(value) => bw.write_bytes(&[value.into(), 0, 0, 0]),
            &ParameterValue::SByte(value) => bw.write_i8s(&[value, 0, 0, 0]),
            &ParameterValue::Byte(value) => bw.write_bytes(&[value, 0, 0, 0]),
            &ParameterValue::Short(value) => bw.write_i16s(&[value, 0]),
            &ParameterValue::Int(value) => bw.write_i32(value),
            &ParameterValue::UInt(value) => bw.write_u32(value),
            &ParameterValue::Float(value) => bw.write_f32(value),
            ParameterValue::String(text) => {
                string_size = ((text.encode_utf16().count() + 1) * 2).next_multiple_of(0x10);
                bw.write_i32(stored_count(string_size)?);
            }
            ParameterValue::Custom(data) => {
                if data.len() % 4 != 0 {
                    return Err(Error::invalid_operation(format!("Unexpected custom data length: {}", data.len())));
                }
                bw.write_i32(stored_count(data.len())?);
            }
            ParameterValue::Color(_) => bw.write_i32(4),
            ParameterValue::Vector2(_) => bw.write_i32(12),
            ParameterValue::Vector3(_) => bw.write_i32(16),
            ParameterValue::IntColor(_) | ParameterValue::Vector4(_) => bw.write_i32(20),
        }

        bw.write_i32(0);
        bw.reserve_i32(format!("SequencesOffset[{index}]"))?;
        bw.write_i32s(&[stored_count(self.sequences.len())?, 0, 0]);

        let end = bw.position();
        match &self.value {
            ParameterValue::String(text) => bw.write_fix_str_w(text, string_size, 0),
            ParameterValue::Custom(data) => bw.write_bytes(data),
            ParameterValue::Color(color) => bw.write_bytes(&[color.r, color.g, color.b, 0]),
            ParameterValue::IntColor(color) => {
                bw.write_i32s(&[color.r.into(), color.g.into(), color.b.into(), color.a.into(), 0]);
            }
            &ParameterValue::Vector2(vector) => bw.write_vector2(vector),
            &ParameterValue::Vector3(vector) => bw.write_vector3(vector),
            &ParameterValue::Vector4(vector) => bw.write_vector4(vector),
            _ => {}
        }
        match self.value.data_type() {
            DataType::Color | DataType::IntColor => value_offset = end,
            DataType::Vector => {
                value_offset = end;
                bw.write_i32(0);
            }
            _ => {}
        }
        Ok(value_offset)
    }
}

/// The parameters written so far with the offsets of their values. Their sequences come at the end of the file.
#[derive(Default)]
struct ParameterList<'a>(Vec<(&'a Parameter, i64)>);

impl<'a> ParameterList<'a> {
    fn write(&mut self, bw: &mut Writer, parameters: &'a [Parameter]) -> Result<()> {
        for parameter in parameters {
            let value_offset = parameter.write(bw, self.0.len())?;
            self.0.push((parameter, value_offset));
        }
        Ok(())
    }

    fn write_sequences(&self, bw: &mut Writer) -> Result<()> {
        for (i, (parameter, value_offset)) in self.0.iter().enumerate() {
            let offset = if parameter.sequences.is_empty() { 0 } else { position(bw)? };
            bw.fill_i32(format!("SequencesOffset[{i}]"), offset)?;
            for (j, sequence) in parameter.sequences.iter().enumerate() {
                sequence.write(bw, *value_offset as i32, &format!("PointsOffset[{i}:{j}]"))?;
            }
        }
        for (i, (parameter, _)) in self.0.iter().enumerate() {
            for (j, sequence) in parameter.sequences.iter().enumerate() {
                bw.fill_i32(format!("PointsOffset[{i}:{j}]"), position(bw)?)?;
                sequence.points.iter().try_for_each(|point| point.write(bw, sequence))?;
            }
        }
        Ok(())
    }
}

/// The position as the format stores it.
fn position(bw: &Writer) -> Result<i32> {
    i32::try_from(bw.position()).map_err(|_| Error::invalid_operation("The file is too large for the format"))
}

const SEQUENCE_SIZE: i32 = 0x1C;

impl Sequence {
    fn point_size(point_type: i32) -> i32 {
        if matches!(point_type, 0 | 1) {
            0x10
        } else {
            0x18
        }
    }

    fn read(br: &mut Reader, value_offset: i32, limit: &mut ReadLimit) -> Result<Self> {
        br.assert_i32(&[SEQUENCE_SIZE])?;
        let point_count = count(br.read_i32()?)?;
        let value_type = DataType::try_from(br.read_u32()?)?;
        let point_type = br.assert_i32(&[0, 1, 2])?;
        br.assert_i32(&[Self::point_size(point_type)])?;
        let points_offset = br.read_i32()?;
        let value_index = br.read_i32()?.wrapping_sub(value_offset);
        let points = limit.at(br, points_offset.into(), |br, _| {
            read_list(br, point_count, |br| Point::read(br, value_type, point_type))
        })?;
        if !matches!(value_type, DataType::Byte | DataType::UInt | DataType::Float) {
            return Err(Error::unsupported(format!("Unsupported sequence value type: {value_type:?}")));
        }
        Ok(Self { value_type, point_type, value_index, points })
    }

    fn write(&self, bw: &mut Writer, value_offset: i32, points_key: &str) -> Result<()> {
        bw.write_i32(SEQUENCE_SIZE);
        bw.write_i32(stored_count(self.points.len())?);
        bw.write_u32(self.value_type as u32);
        bw.write_i32s(&[self.point_type, Self::point_size(self.point_type)]);
        bw.reserve_i32(points_key)?;
        if !matches!(self.value_type, DataType::Byte | DataType::UInt | DataType::Float) {
            return Err(Error::unsupported(format!("Unsupported sequence value type: {:?}", self.value_type)));
        }
        bw.write_i32(value_offset.wrapping_add(self.value_index));
        Ok(())
    }
}

impl Point {
    fn read(br: &mut Reader, value_type: DataType, point_type: i32) -> Result<Self> {
        let value = match value_type {
            DataType::Byte => {
                let value = br.read_u8()?;
                br.assert_i16(&[0])?;
                br.assert_u8(&[0])?;
                PointValue::Byte(value)
            }
            DataType::UInt => PointValue::UInt(br.read_u32()?),
            DataType::Float => PointValue::Float(br.read_f32()?),
            _ => return Err(Error::unsupported(format!("Unsupported sequence value type: {value_type:?}"))),
        };
        br.assert_i32(&[0])?;
        let unk08 = br.read_i32()?;
        br.assert_i32(&[0])?;
        // These could have the sequence's type too, but the few with bytes are all 0
        let (unk10, unk14) = if point_type == 2 { (br.read_f32()?, br.read_f32()?) } else { (0.0, 0.0) };
        Ok(Self { value, unk08, unk10, unk14 })
    }

    fn write(&self, bw: &mut Writer, sequence: &Sequence) -> Result<()> {
        match (self.value, sequence.value_type) {
            (PointValue::Byte(value), DataType::Byte) => bw.write_bytes(&[value, 0, 0, 0]),
            (PointValue::UInt(value), DataType::UInt) => bw.write_u32(value),
            (PointValue::Float(value), DataType::Float) => bw.write_f32(value),
            (value, value_type) => {
                return Err(Error::invalid_operation(format!("{value:?} is in a sequence of {value_type:?}")));
            }
        }
        bw.write_i32s(&[0, self.unk08, 0]);
        if sequence.point_type == 2 {
            bw.write_f32s(&[self.unk10, self.unk14]);
        }
        Ok(())
    }
}
