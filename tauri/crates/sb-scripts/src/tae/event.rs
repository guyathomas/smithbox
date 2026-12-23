use super::animation::padded_offset_after_field;
use super::TaeFormat;
use sb_io::{Reader, Result, Writer};
use serde::{Deserialize, Serialize};

/// An action or effect triggered at a certain time during an animation.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub event_type: i32,
    /// The group that contains this event, as a place in the animation's `event_groups`.
    pub group: Option<usize>,
    /// Follows the event type in the 64-bit formats. So far confirmed to be used in SOTFS and SDT.
    pub unk04: i32,
    pub start_time: f32,
    /// `INFINITE_END` for an event that lasts to the end of the animation.
    pub end_time: f32,
    /// The end time read was the value of `INFINITE_END` itself (AC6 AEG300_900) rather than an infinite one, so it is
    /// written back as that.
    pub read_end_time_as_placeholder_value: bool,
    /// The parameters as raw bytes, which may include some padding. An `EventTemplate` gives their values.
    pub parameter_bytes: Vec<u8>,
    /// The place of the event in the animation it was read from.
    pub read_index: Option<usize>,
}

impl Event {
    /// The end time that stands for an infinite one. A later end time is a real one: AC6 asset animations run to 206 s.
    pub const INFINITE_END: f32 = 100.0;

    pub fn new(start_time: f32, end_time: f32, event_type: i32, unk04: i32, parameter_bytes: Vec<u8>) -> Self {
        Self { start_time, end_time, event_type, unk04, parameter_bytes, ..Self::default() }
    }

    /// The end time as files store it, with f32::MAX for an infinite one.
    pub fn stored_end_time(&self) -> f32 {
        if self.end_time == Self::INFINITE_END && !self.read_end_time_as_placeholder_value {
            f32::MAX
        } else {
            self.end_time
        }
    }

    /// Whether the event lasts to the end of the animation.
    pub fn is_infinite_end(&self) -> bool {
        self.stored_end_time() == f32::MAX
    }

    /// Reads all but the parameters, and returns their offset.
    pub(super) fn read(br: &mut Reader, format: TaeFormat, index: usize) -> Result<(Self, i64)> {
        let start_time_offset = br.read_varint()?;
        let end_time_offset = br.read_varint()?;
        let event_data_offset = br.read_varint()?;
        if matches!(format, TaeFormat::DES | TaeFormat::DESR) {
            br.pad(0x10)?;
        }

        let mut event = Self { read_index: Some(index), ..Self::default() };
        event.start_time = br.get_f32(start_time_offset)?;
        event.end_time = br.get_f32(end_time_offset)?;
        event.read_end_time_as_placeholder_value = event.end_time == Self::INFINITE_END;
        if event.end_time == f32::MAX {
            event.end_time = Self::INFINITE_END;
        }

        let parameters_offset = br.at(event_data_offset, |br| {
            event.event_type = br.read_i32()?;
            if br.varint_long {
                event.unk04 = br.read_i32()?;
            }
            // The parameters always follow, also when the offset is 0 for having none
            let offset = padded_offset_after_field(br, format);
            br.assert_varint(&[offset, 0])?;
            Ok(offset)
        })?;
        Ok((event, parameters_offset))
    }

    pub(super) fn write_data(&self, bw: &mut Writer, animation: usize, index: usize, format: TaeFormat) -> Result<()> {
        bw.fill_varint(format!("EventDataOffset{animation}:{index}"), bw.position())?;
        bw.write_i32(self.event_type);
        // Only the 64-bit formats have it: DES and DS1 go straight to the parameters offset
        if bw.varint_long {
            bw.write_i32(self.unk04);
        }

        // DS1: every event without parameters has 0 there, and the game checks for it
        let has_no_offset = format == TaeFormat::SDT && self.event_type == 943
            || format == TaeFormat::DS1 && self.parameter_bytes.is_empty();
        bw.reserve_varint("EventDataParametersOffset")?;
        if format == TaeFormat::DES {
            bw.write_i64(0);
        }
        bw.fill_varint("EventDataParametersOffset", if has_no_offset { 0 } else { bw.position() })?;

        bw.write_bytes(&self.parameter_bytes);
        if bw.varint_long || format == TaeFormat::DES {
            bw.pad(0x10)?;
        }
        Ok(())
    }
}
