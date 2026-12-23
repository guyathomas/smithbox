use serde::Serialize;
use std::borrow::Cow;

/// The start of a Wwise sound (WEM), which is a RIFF file, or RIFX if it is big-endian: codec, rate, channels and length.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct WemHeader {
    pub format_tag: u16,
    pub channels: u16,
    pub sample_rate: i32,
    pub avg_bytes_per_sec: i32,
    pub data_size: i32,
    /// The number of samples, which Vorbis and Opus sounds have in their format. It is that of the whole sound, even in a
    /// bank that has only its start.
    pub sample_count: Option<u32>,
}

const VORBIS: u16 = 0xFFFF;
const OPUS: [u16; 2] = [0x3040, 0x3041];
const PCM: [u16; 2] = [0x0001, 0xFFFE];
const ADPCM: u16 = 0x0002;

impl WemHeader {
    /// Needs only the start of the wem. `None` if it isn't one: banks also have data for Wwise's plug-ins.
    pub fn read(data: &[u8]) -> Option<Self> {
        if data.len() < 12 {
            return None;
        }
        let big_endian = match &data[..4] {
            b"RIFF" => false,
            b"RIFX" => true,
            _ => return None,
        };
        let u16_at = |at: usize| {
            let bytes = *data.get(at..)?.first_chunk()?;
            Some(if big_endian { u16::from_be_bytes(bytes) } else { u16::from_le_bytes(bytes) })
        };
        let u32_at = |at: usize| {
            let bytes = *data.get(at..)?.first_chunk()?;
            Some(if big_endian { u32::from_be_bytes(bytes) } else { u32::from_le_bytes(bytes) })
        };

        let mut header: Option<Self> = None;
        let mut data_size = 0;
        let mut at = 12;
        while let Some(chunk) = data.get(at..).and_then(|rest| rest.get(..8)) {
            let size = u32_at(at + 4)? as i32;
            let body = at + 8;
            if chunk.starts_with(b"fmt ") && body + 16 <= data.len() {
                let format = header.get_or_insert_default();
                format.format_tag = u16_at(body)?;
                format.channels = u16_at(body + 2)?;
                format.sample_rate = u32_at(body + 4)? as i32;
                format.avg_bytes_per_sec = u32_at(body + 8)? as i32;
                if (format.format_tag == VORBIS || OPUS.contains(&format.format_tag)) && size >= 0x1C {
                    format.sample_count = u32_at(body + 0x18).or(format.sample_count);
                }
            } else if chunk.starts_with(b"data") {
                data_size = size;
                break;
            }
            // Where a size isn't possible, what was read so far counts
            let Ok(size) = usize::try_from(size) else { break };
            at = body + size + (size & 1);
        }
        header.map(|header| Self { data_size, ..header })
    }

    pub fn approx_seconds(&self) -> f64 {
        if self.avg_bytes_per_sec > 0 {
            f64::from(self.data_size) / f64::from(self.avg_bytes_per_sec)
        } else {
            0.0
        }
    }

    /// The length from the number of samples if it has one, or else roughly from the size.
    pub fn seconds(&self) -> f64 {
        match self.sample_count {
            Some(count) if self.seconds_exact() => f64::from(count) / f64::from(self.sample_rate),
            _ => self.approx_seconds(),
        }
    }

    pub fn seconds_exact(&self) -> bool {
        self.sample_count.is_some_and(|count| count > 0) && self.sample_rate > 0
    }

    pub fn codec(&self) -> Cow<'static, str> {
        match self.format_tag {
            VORBIS => "Vorbis".into(),
            tag if OPUS.contains(&tag) => "Opus".into(),
            ADPCM => "ADPCM".into(),
            0x8311 => "Platinum ADPCM".into(),
            tag if PCM.contains(&tag) => "PCM".into(),
            0x0166 => "XMA2".into(),
            tag => format!("0x{tag:04X}").into(),
        }
    }

    /// The plug-in ID a sound object needs to play it, or `None` if the codec isn't known.
    pub fn plugin_id(&self) -> Option<u32> {
        match self.format_tag {
            VORBIS => Some(0x00040001),
            tag if OPUS.contains(&tag) => Some(0x00140001),
            ADPCM => Some(0x00020001),
            tag if PCM.contains(&tag) => Some(0x00010001),
            _ => None,
        }
    }
}
