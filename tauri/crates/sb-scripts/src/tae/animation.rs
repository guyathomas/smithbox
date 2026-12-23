use super::{Event, EventGroup, TaeFormat};
use crate::util::{count, stored_count};
use sb_io::{Error, Reader, Result, Writer};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Animation {
    pub id: i64,
    /// Timed events in this animation.
    pub events: Vec<Event>,
    /// Groups of events. Events refer to them by their place here, so use `remove_event_group` to take one out.
    pub event_groups: Vec<EventGroup>,
    pub mini_header: AnimMiniHeader,
    pub anim_file_name: String,
    /// The anim file struct was empty: type 0 and a null name offset offset, 16 bytes with no mini header or name after
    /// it (AC6 c0100/c0200/c0300 a330/a331, the first animation). Written back the same way while the mini header and
    /// name stay at their defaults.
    pub empty_anim_file: bool,
    /// The anim file struct ended after the mini header, without the two zero varints, and the name offset pointed at
    /// its end, where the name is if there is one (AC6 /other/movtae.movtae, every animation; some name a movie,
    /// "1010.mp4"). Written the same way.
    pub no_anim_file_tail: bool,
    /// The times table as read, written again along with the times the events use now: it can hold times no event uses
    /// any more (AC6 AEG120_106: 54 times, 44 used).
    pub read_times: Vec<f32>,
    /// The place of the animation in the file it was read from.
    pub read_index: Option<usize>,
    /// The `read_index` of the earlier animation whose body this one shared when read (AC6 asset TAEs: several
    /// animation IDs pointing at one body). Written shared again while the two are still identical and both listed.
    pub shared_body_source: Option<usize>,
}

/// Where the animation's motion data and events come from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum AnimMiniHeader {
    Standard(StandardMiniHeader),
    /// The animation takes its motion data and all of its events from another animation.
    ImportOtherAnim {
        import_from_anim_id: i32,
        /// Usually -1.
        unknown: i32,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandardMiniHeader {
    /// Makes the animation loop by default. Only relevant for animations not controlled by ESD or HKS, such as ObjAct
    /// animations.
    pub is_loop_by_default: bool,
    /// Whether to import the HKX (the motion data) of the animation `import_hkx_source_anim_id`.
    pub imports_hkx: bool,
    /// Whether to allow this animation to be loaded from delayload anibnds, such as the c0000_cXXXX.anibnd player throw
    /// anibnds. Not in DES and DESR.
    pub allow_delay_load: bool,
    pub import_hkx_source_anim_id: i32,
    /// The byte after the delay load flag (not DES and DESR), 0 except in AC6 movtae anim 14 (1).
    pub unk03: u8,
    /// DES only: the bytes where later games keep the delay load flag and a pad byte. The exporter left stale memory
    /// there (values near the struct's own offset, 0xEEEF).
    pub des_leftover_bytes: u16,
    /// DES only: the loop and import bytes as read. Some hold stale values (0x2E, 0x8C) rather than 0 or 1; a byte is
    /// written back as read while its flag is unchanged.
    pub des_loop_byte: u8,
    pub des_imports_byte: u8,
}

/// What reading an animation tells about the file besides the animation itself.
pub(super) struct ReadBody {
    pub offset: i64,
    /// Where the parts of the animation that hold anything start.
    pub parts: Vec<i64>,
    /// Where the last event's parameters start, when the animation has no groups that tell where they end.
    pub unsized_parameters: Option<i64>,
}

impl Default for AnimMiniHeader {
    fn default() -> Self {
        Self::Standard(StandardMiniHeader::default())
    }
}

impl AnimMiniHeader {
    fn type_code(&self) -> i64 {
        match self {
            Self::Standard(_) => 0,
            Self::ImportOtherAnim { .. } => 1,
        }
    }

    fn read(br: &mut Reader, type_code: u32, format: TaeFormat) -> Result<Self> {
        if type_code == 0 {
            return StandardMiniHeader::read(br, format).map(Self::Standard);
        }
        let (first, second) = (br.read_i32()?, br.read_i32()?);
        if format == TaeFormat::DES {
            br.pad(0x10)?;
        }
        let (import_from_anim_id, unknown) = if format == TaeFormat::DESR { (second, first) } else { (first, second) };
        Ok(Self::ImportOtherAnim { import_from_anim_id, unknown })
    }

    fn write(&self, bw: &mut Writer, format: TaeFormat) -> Result<()> {
        match self {
            Self::Standard(header) => header.write(bw, format),
            Self::ImportOtherAnim { import_from_anim_id, unknown } => {
                if format == TaeFormat::DESR {
                    bw.write_i32s(&[*unknown, *import_from_anim_id]);
                } else {
                    bw.write_i32s(&[*import_from_anim_id, *unknown]);
                }
                if format == TaeFormat::DES {
                    bw.pad(0x10)?;
                }
            }
        }
        Ok(())
    }
}

impl StandardMiniHeader {
    fn read(br: &mut Reader, format: TaeFormat) -> Result<Self> {
        let mut header = Self::default();
        if format == TaeFormat::DESR {
            header.import_hkx_source_anim_id = br.read_i32()?;
            header.is_loop_by_default = br.read_u8()? != 0;
            header.imports_hkx = br.read_u8()? != 0;
            br.read_u8()?;
            br.read_u8()?;
            return Ok(header);
        }

        header.des_loop_byte = br.read_u8()?;
        header.des_imports_byte = br.read_u8()?;
        header.is_loop_by_default = header.des_loop_byte != 0;
        header.imports_hkx = header.des_imports_byte != 0;
        if format == TaeFormat::DES {
            header.des_leftover_bytes = br.read_u16()?;
        } else {
            header.allow_delay_load = br.read_u8()? != 0;
            header.unk03 = br.read_u8()?;
        }
        header.import_hkx_source_anim_id = br.read_i32()?;
        Ok(header)
    }

    fn write(&self, bw: &mut Writer, format: TaeFormat) {
        // A byte that still says the same as the flag is kept
        let des_byte = |flag: bool, byte: u8| if flag == (byte != 0) { byte } else { flag.into() };
        match format {
            TaeFormat::DESR => {
                bw.write_i32(self.import_hkx_source_anim_id);
                bw.write_bool(self.is_loop_by_default);
                bw.write_bool(self.imports_hkx);
                bw.write_u8(0);
                bw.write_u8(0);
                return;
            }
            TaeFormat::DES => {
                bw.write_u8(des_byte(self.is_loop_by_default, self.des_loop_byte));
                bw.write_u8(des_byte(self.imports_hkx, self.des_imports_byte));
                bw.write_u16(self.des_leftover_bytes);
            }
            _ => {
                bw.write_bool(self.is_loop_by_default);
                bw.write_bool(self.imports_hkx);
                bw.write_bool(self.allow_delay_load);
                bw.write_u8(self.unk03);
            }
        }
        bw.write_i32(self.import_hkx_source_anim_id);
    }

    /// The parts of the header that aren't leftovers.
    fn settings(&self) -> (bool, bool, bool, i32, u8) {
        let id = self.import_hkx_source_anim_id;
        (self.is_loop_by_default, self.imports_hkx, self.allow_delay_load, id, self.unk03)
    }
}

/// Where the parts of an animation are.
struct Body {
    event_count: i32,
    event_headers_offset: i64,
    event_group_count: i32,
    event_groups_offset: i64,
    times_count: i32,
    times_offset: i64,
    anim_file_offset: i64,
}

impl Body {
    fn read(br: &mut Reader, format: TaeFormat) -> Result<Self> {
        let body;
        match format {
            TaeFormat::DS1 | TaeFormat::DES => {
                body = Self {
                    event_count: br.read_i32()?,
                    event_headers_offset: br.read_varint()?,
                    event_group_count: br.read_i32()?,
                    event_groups_offset: br.read_varint()?,
                    times_count: br.read_i32()?,
                    times_offset: br.read_varint()?,
                    anim_file_offset: br.read_varint()?,
                };
                if format == TaeFormat::DES {
                    for _ in 0..5 {
                        br.assert_i32(&[0])?;
                    }
                }
            }
            TaeFormat::DESR => {
                let (event_count, event_group_count, times_count) = (br.read_i32()?, br.read_i32()?, br.read_i32()?);
                br.assert_i32(&[0])?;
                body = Self {
                    event_count,
                    event_group_count,
                    times_count,
                    event_headers_offset: br.read_varint()?,
                    event_groups_offset: br.read_varint()?,
                    times_offset: br.read_varint()?,
                    anim_file_offset: br.read_varint()?,
                };
            }
            _ => {
                body = Self {
                    event_headers_offset: br.read_varint()?,
                    event_groups_offset: br.read_varint()?,
                    times_offset: br.read_varint()?,
                    anim_file_offset: br.read_varint()?,
                    event_count: br.read_i32()?,
                    event_group_count: br.read_i32()?,
                    times_count: br.read_i32()?,
                };
                br.assert_i32(&[0])?;
            }
        }
        Ok(body)
    }
}

impl Animation {
    pub fn new(id: i64, mini_header: AnimMiniHeader, anim_file_name: impl Into<String>) -> Self {
        Self {
            id,
            events: Vec::new(),
            event_groups: Vec::new(),
            mini_header,
            anim_file_name: anim_file_name.into(),
            empty_anim_file: false,
            no_anim_file_tail: false,
            read_times: Vec::new(),
            read_index: None,
            shared_body_source: None,
        }
    }

    /// A copy to add under another ID, which doesn't count as the animation that was read.
    pub fn copy_as(&self, id: i64, anim_file_name: impl Into<String>) -> Self {
        let mut copy = Self::new(id, self.mini_header.clone(), anim_file_name);
        copy.events = self.events.iter().map(|e| Event { read_index: None, ..e.clone() }).collect();
        copy.event_groups =
            self.event_groups.iter().map(|g| EventGroup { read_order: Vec::new(), ..g.clone() }).collect();
        copy
    }

    /// Takes a group out, leaving its events without one.
    pub fn remove_event_group(&mut self, index: usize) -> EventGroup {
        for event in &mut self.events {
            event.group = match event.group {
                Some(group) if group == index => None,
                Some(group) if group > index => Some(group - 1),
                group => group,
            };
        }
        self.event_groups.remove(index)
    }

    /// The events of a group, as places in `events`, in the order they are written.
    pub fn group_members(&self, group: usize) -> Vec<usize> {
        let members: Vec<usize> = (0..self.events.len()).filter(|&i| self.events[i].group == Some(group)).collect();

        // The order as read (not always ascending in AC6), while the group still has the same events
        let read_order = self.event_groups.get(group).map_or(&[][..], |g| &g.read_order);
        if read_order.len() == members.len() {
            let places: HashMap<usize, usize> =
                members.iter().filter_map(|&i| Some((self.events[i].read_index?, i))).collect();
            let order: Option<Vec<usize>> = read_order.iter().map(|read| places.get(read).copied()).collect();
            if let Some(order) = order.filter(|_| places.len() == members.len()) {
                return order;
            }
        }
        members
    }

    /// Whether everything the body and its data hold (all but the ID) is the same as in the other animation.
    pub fn has_same_body_as(&self, other: &Self) -> bool {
        let same_header = match (&self.mini_header, &other.mini_header) {
            (AnimMiniHeader::Standard(a), AnimMiniHeader::Standard(b)) => a.settings() == b.settings(),
            (a, b) => a == b,
        };
        let group_of = |animation: &Self, event: &Event| event.group.filter(|&g| g < animation.event_groups.len());
        let same_event = |(a, b): (&Event, &Event)| {
            a.start_time == b.start_time
                && a.stored_end_time() == b.stored_end_time()
                && a.unk04 == b.unk04
                && a.event_type == b.event_type
                && a.parameter_bytes == b.parameter_bytes
                && group_of(self, a) == group_of(other, b)
        };
        let same_group = |(a, b): (&EventGroup, &EventGroup)| {
            a.group_type == b.group_type
                && a.cutscene_entity == b.cutscene_entity
                && a.raw_group_data.as_deref().unwrap_or_default() == b.raw_group_data.as_deref().unwrap_or_default()
        };
        same_header
            && self.anim_file_name == other.anim_file_name
            && self.empty_anim_file == other.empty_anim_file
            && self.no_anim_file_tail == other.no_anim_file_tail
            && self.events.len() == other.events.len()
            && self.event_groups.len() == other.event_groups.len()
            && self.events.iter().zip(&other.events).all(same_event)
            && self.event_groups.iter().zip(&other.event_groups).all(same_group)
    }

    pub(super) fn read(br: &mut Reader, format: TaeFormat, index: usize) -> Result<(Self, ReadBody)> {
        let id = br.read_varint()?;
        let offset = br.read_varint()?;
        if format == TaeFormat::DES {
            br.pad(0x10)?;
        }

        let mut animation = Self::new(id, AnimMiniHeader::default(), "");
        animation.read_index = Some(index);
        let body = br.at(offset, |br| Body::read(br, format))?;

        if body.times_offset > 0 && body.times_count > 0 {
            animation.read_times = br.get_f32s(body.times_offset, count(body.times_count)?)?;
        }
        let unsized_parameters = animation.read_events(br, &body, format)?;
        br.at(body.anim_file_offset, |br| animation.read_anim_file(br, body.times_offset, format))?;
        let parts = [
            (true, offset),
            (true, body.anim_file_offset),
            (body.times_count > 0, body.times_offset),
            (body.event_count > 0, body.event_headers_offset),
            (body.event_group_count > 0, body.event_groups_offset),
        ];
        let parts = parts.into_iter().filter_map(|(exists, offset)| exists.then_some(offset)).collect();
        Ok((animation, ReadBody { offset, parts, unsized_parameters }))
    }

    /// Reads the events and their groups. Returns the start of the last event's parameters if they aren't read yet.
    fn read_events(&mut self, br: &mut Reader, body: &Body, format: TaeFormat) -> Result<Option<i64>> {
        let mut places = HashMap::new();
        let mut parameter_offsets = Vec::new();
        br.at(body.event_headers_offset, |br| {
            for i in 0..count(body.event_count)? {
                places.insert(br.position(), i);
                let (event, parameters_offset) = Event::read(br, format, i)?;
                self.events.push(event);
                parameter_offsets.push(parameters_offset);
            }
            Ok(())
        })?;

        // No length is stored: the parameters of an event run up to the data of the next one, which starts with its
        // type and parameters offset, plus the unknown in the 64-bit formats. DES pads that to 0x10.
        let data_header_size = if br.varint_long || format == TaeFormat::DES { 16 } else { 8 };
        for (event, offsets) in self.events.iter_mut().zip(parameter_offsets.windows(2)) {
            let size = count(offsets[1] - offsets[0] - data_header_size)?;
            event.parameter_bytes = br.get_bytes(offsets[0], size)?.to_vec();
        }
        // Those of the last event run up to the groups
        let mut unsized_parameters = None;
        if let (Some(event), Some(&offset)) = (self.events.last_mut(), parameter_offsets.last()) {
            if body.event_groups_offset == 0 {
                unsized_parameters = Some(offset);
            } else {
                let size = count(body.event_groups_offset.saturating_sub(offset))?;
                event.parameter_bytes = br.get_bytes(offset, size)?.to_vec();
            }
        }

        br.at(body.event_groups_offset, |br| {
            for i in 0..count(body.event_group_count)? {
                let (mut group, header_offsets) = EventGroup::read(br, format)?;
                for offset in header_offsets {
                    let &place = places
                        .get(&offset)
                        .ok_or_else(|| Error::invalid_data(format!("There is no TAE event at 0x{offset:X}.")))?;
                    if self.events[place].group.replace(i).is_some() {
                        return Err(Error::invalid_data("TAE event in multiple groups."));
                    }
                    group.read_order.push(place);
                }
                self.event_groups.push(group);
            }
            Ok(())
        })?;
        Ok(unsized_parameters)
    }

    fn read_anim_file(&mut self, br: &mut Reader, times_offset: i64, format: TaeFormat) -> Result<()> {
        let mini_header_type = br.read_u32()?;
        if mini_header_type > 1 {
            return Err(Error::invalid_data(format!("Unknown animation mini header type: 0x{mini_header_type:X}")));
        }
        if br.varint_long {
            br.assert_i32(&[0])?;
        }

        // An empty struct: no name offset offset, and nothing after it
        if br.varint_long && format != TaeFormat::DESR && mini_header_type == 0 && br.get_i64(br.position())? == 0 {
            self.empty_anim_file = true;
            return Ok(());
        }

        // Only the lower half of the 64-bit offsets, as DESR has bad data in the upper half
        let name_offset_offset = padded_offset_after_field(br, format);
        br.assert_i32(&[name_offset_offset as i32])?;
        br.set_position(name_offset_offset);
        let name_offset = i64::from(br.read_i32()?);
        if br.varint_long {
            br.read_i32()?;
        }

        self.mini_header = AnimMiniHeader::read(br, mini_header_type, format)?;
        if !format.is_early() {
            // The name offset pointing here means the struct ends without its two zeros
            self.no_anim_file_tail = name_offset == br.position();
            if !self.no_anim_file_tail {
                br.assert_varint(&[0])?;
                br.assert_varint(&[0])?;
            }
        } else if format != TaeFormat::DESR && br.position() < br.length() {
            br.assert_varint(&[0])?;
            if mini_header_type == 1 {
                br.assert_varint(&[0])?;
            }
        }

        self.anim_file_name = read_anim_file_name(br, name_offset, times_offset, format)?;
        Ok(())
    }

    pub(super) fn write_header(&self, bw: &mut Writer, index: usize, format: TaeFormat) -> Result<()> {
        bw.write_varint(self.id);
        bw.reserve_varint(format!("AnimationOffset{index}"))?;
        if format == TaeFormat::DES {
            bw.pad(0x10)?;
        }
        Ok(())
    }

    pub(super) fn write_body(&self, bw: &mut Writer, index: usize, format: TaeFormat) -> Result<()> {
        bw.fill_varint(format!("AnimationOffset{index}"), bw.position())?;
        let event_count = stored_count(self.events.len())?;
        let event_group_count = stored_count(self.event_groups.len())?;
        let event_headers_offset = format!("EventHeadersOffset{index}");
        let event_groups_offset = format!("EventGroupHeadersOffset{index}");
        let times_count = format!("TimesCount{index}");
        let times_offset = format!("TimesOffset{index}");
        let anim_file_offset = format!("AnimFileOffset{index}");

        match format {
            TaeFormat::DS1 | TaeFormat::DES => {
                bw.write_i32(event_count);
                bw.reserve_varint(event_headers_offset)?;
                bw.write_i32(event_group_count);
                bw.reserve_varint(event_groups_offset)?;
                bw.reserve_i32(times_count)?;
                bw.reserve_varint(times_offset)?;
                bw.reserve_varint(anim_file_offset)?;
                if format == TaeFormat::DES {
                    bw.write_i32s(&[0; 5]);
                }
            }
            TaeFormat::DESR => {
                bw.write_i32(event_count);
                bw.write_i32(event_group_count);
                bw.reserve_i32(times_count)?;
                bw.write_i32(0);
                bw.reserve_varint(event_headers_offset)?;
                bw.reserve_varint(event_groups_offset)?;
                bw.reserve_varint(times_offset)?;
                bw.reserve_varint(anim_file_offset)?;
            }
            _ => {
                bw.reserve_varint(event_headers_offset)?;
                bw.reserve_varint(event_groups_offset)?;
                bw.reserve_varint(times_offset)?;
                bw.reserve_varint(anim_file_offset)?;
                bw.write_i32(event_count);
                bw.write_i32(event_group_count);
                bw.reserve_i32(times_count)?;
                bw.write_i32(0);
            }
        }
        Ok(())
    }

    /// Writes everything the body points at.
    pub(super) fn write_data(&self, bw: &mut Writer, index: usize, format: TaeFormat) -> Result<()> {
        self.write_anim_file(bw, index, format)?;
        let times = self.write_times(bw, index, format)?;

        let offset = if self.events.is_empty() { 0 } else { bw.position() };
        bw.fill_varint(format!("EventHeadersOffset{index}"), offset)?;
        let mut event_header_offsets = Vec::with_capacity(self.events.len());
        for (i, event) in self.events.iter().enumerate() {
            event_header_offsets.push(bw.position());
            bw.write_varint(times.offset(event.start_time));
            bw.write_varint(times.offset(event.stored_end_time()));
            bw.reserve_varint(format!("EventDataOffset{index}:{i}"))?;
            if matches!(format, TaeFormat::DES | TaeFormat::DESR) {
                bw.pad(0x10)?;
            }
        }
        for (i, event) in self.events.iter().enumerate() {
            event.write_data(bw, index, i, format)?;
        }

        let offset = if self.event_groups.is_empty() { 0 } else { bw.position() };
        bw.fill_varint(format!("EventGroupHeadersOffset{index}"), offset)?;
        let members: Vec<Vec<usize>> = (0..self.event_groups.len()).map(|g| self.group_members(g)).collect();
        for (i, group) in self.event_groups.iter().enumerate() {
            group.write_header(bw, index, i, members[i].len(), format)?;
        }
        for (i, group) in self.event_groups.iter().enumerate() {
            let offsets: Vec<i64> = members[i].iter().map(|&event| event_header_offsets[event]).collect();
            group.write_data(bw, index, i, &offsets, format)?;
        }
        Ok(())
    }

    fn write_anim_file(&self, bw: &mut Writer, index: usize, format: TaeFormat) -> Result<()> {
        bw.fill_varint(format!("AnimFileOffset{index}"), bw.position())?;
        bw.write_varint(self.mini_header.type_code());

        // Kept empty while nothing has been set that the full struct would hold
        let is_default = match &self.mini_header {
            AnimMiniHeader::Standard(header) => header.settings() == StandardMiniHeader::default().settings(),
            AnimMiniHeader::ImportOtherAnim { .. } => false,
        };
        if self.empty_anim_file && !format.is_early() && self.anim_file_name.is_empty() && is_default {
            bw.write_varint(0);
            return Ok(());
        }

        bw.reserve_varint("AnimFileNameOffsetOffset")?;
        if format == TaeFormat::DES {
            bw.pad(0x10)?;
        }
        bw.fill_varint("AnimFileNameOffsetOffset", bw.position())?;
        bw.reserve_varint("AnimFileNameOffset")?;
        self.mini_header.write(bw, format)?;

        if !format.is_early() {
            // Without them the name, if there is one, follows the mini header (movtae "1010.mp4")
            if !self.no_anim_file_tail {
                bw.write_varints(&[0; 2]);
            }
        } else {
            let zeros = if matches!(self.mini_header, AnimMiniHeader::ImportOtherAnim { .. }) { 2 } else { 1 };
            bw.write_pattern(zeros * 4, 0);
        }

        // DES aligns the name to 0x10; only ImportOtherAnim structs don't already end aligned
        if format == TaeFormat::DES {
            bw.pad(0x10)?;
        }
        bw.fill_varint("AnimFileNameOffset", bw.position())?;
        if !self.anim_file_name.trim().is_empty() {
            bw.write_utf16(&self.anim_file_name, true);
            if format != TaeFormat::DS1 {
                bw.pad(0x10)?;
            }
        }
        Ok(())
    }

    fn write_times(&self, bw: &mut Writer, index: usize, format: TaeFormat) -> Result<Times> {
        let mut times = Times::default();
        self.read_times.iter().for_each(|&time| times.add(time));
        for event in &self.events {
            times.add(event.start_time);
            times.add(event.stored_end_time());
        }

        bw.fill_i32(format!("TimesCount{index}"), stored_count(times.sorted.len())?)?;
        times.start = if times.sorted.is_empty() { 0 } else { bw.position() };
        bw.fill_varint(format!("TimesOffset{index}"), times.start)?;
        bw.write_f32s(&times.sorted);
        if format != TaeFormat::DS1 {
            bw.pad(0x10)?;
        }
        Ok(times)
    }
}

/// The table of an animation's times, each listed once.
#[derive(Default)]
struct Times {
    sorted: Vec<f32>,
    start: i64,
}

impl Times {
    fn find(&self, time: f32) -> Result<usize, usize> {
        // .NET's order: NaN before everything else, and all zeros and NaNs equal
        self.sorted.binary_search_by(|t| {
            t.partial_cmp(&time).unwrap_or_else(|| match (t.is_nan(), time.is_nan()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Less,
                _ => Ordering::Greater,
            })
        })
    }

    fn add(&mut self, time: f32) {
        if let Err(place) = self.find(time) {
            self.sorted.insert(place, time);
        }
    }

    /// Where a time that was added is written.
    fn offset(&self, time: f32) -> i64 {
        self.start + self.find(time).unwrap_or_else(|place| place) as i64 * 4
    }
}

/// Where a structure that follows an offset of it starts: DES aligns those to 0x10.
pub(super) fn padded_offset_after_field(br: &Reader, format: TaeFormat) -> i64 {
    let offset = br.position() + br.varint_size();
    if format == TaeFormat::DES {
        offset + (0x10 - offset % 0x10) % 0x10
    } else {
        offset
    }
}

fn read_anim_file_name(br: &mut Reader, offset: i64, times_offset: i64, format: TaeFormat) -> Result<String> {
    // A nameless animation's name offset points at whatever follows its struct: the end of the file, the times table,
    // or the next animation's struct
    if offset + 2 > br.length() || offset == times_offset || is_anim_file_struct_at(br, offset, format)? {
        return Ok(String::new());
    }
    if offset + 8 <= br.length() && br.get_i64(offset)? == 1 {
        return Ok(String::new());
    }
    let float_check = if offset + 4 <= br.length() { br.get_f32(offset)? } else { 0.0 };
    if (0.016667..=100.0).contains(&float_check) {
        return Ok(String::new());
    }

    // Files saved by the versions of Smithbox that read such an offset as a name hold it as text: it is no name either
    let name = br.get_utf16(offset)?;
    Ok(if name.chars().all(|c| c < ' ') { String::new() } else { name })
}

/// Whether an animation file struct starts at the offset: a mini header type followed by its name offset offset, which
/// points just past itself (padded to 0x10 in DES).
fn is_anim_file_struct_at(br: &mut Reader, offset: i64, format: TaeFormat) -> Result<bool> {
    let after_field = offset + 2 * br.varint_size();
    if after_field > br.length() || !matches!(br.get_i32(offset)?, 0 | 1) {
        return Ok(false);
    }
    let name_offset_offset = br.get_varint(offset + br.varint_size())?;
    Ok(if format == TaeFormat::DES {
        (after_field..after_field + 0x10).contains(&name_offset_offset)
    } else {
        name_offset_offset == after_field
    })
}
