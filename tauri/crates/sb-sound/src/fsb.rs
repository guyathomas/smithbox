use crate::data::Data;
use sb_io::{Error, Result};
use serde::Serialize;
use std::borrow::Cow;
use std::sync::Arc;

/// An FMOD sample bank: FSB5 (DS2, DS2S, BB, DS3, SDT) or FSB4 (DS1, DS1R, DS2, BB). Only the header, the samples and
/// their names are read. Encrypted banks (the music of DS3 and SDT) are decrypted with the game's key first.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FsbFile<'a> {
    /// "FSB5" or "FSB4"
    pub version: &'static str,
    pub codec: Arc<str>,
    pub was_encrypted: bool,
    pub samples: Vec<Sample>,
    /// The bank as vgmstream needs it: decrypted, or else the data that was read.
    #[serde(skip)]
    pub bytes: Cow<'a, [u8]>,
}

/// A sound of a bank. For vgmstream its number is its place in the list, counted from 1.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sample {
    pub name: Option<Arc<str>>,
    pub sample_rate: i32,
    pub channels: i32,
    pub sample_count: u32,
    pub loop_start: Option<u32>,
    pub loop_end: Option<u32>,
    pub codec: Arc<str>,
    /// Bytes of audio, if the bank says. 0 for placeholders such as DS2's c7310blank.wav, which still have a length.
    pub data_size: Option<i64>,
}

/// The keys of the games that encrypt banks. A bank is its bytes with their bits reversed, XORed with the key.
const KEYS: [&[u8]; 2] = [
    b"FDPrVuT4fAFvdHJYAgyMzRF4EcBAnKg",  // DS3
    b"G0KTrWjS9syqF7vVD6RaVXlFD91gMgkC", // SDT
];

const FSB5_CODECS: [&str; 18] = [
    "None",
    "PCM8",
    "PCM16",
    "PCM24",
    "PCM32",
    "PCM Float",
    "GC ADPCM",
    "IMA ADPCM",
    "VAG",
    "HEVAG",
    "XMA",
    "MPEG",
    "CELT",
    "ATRAC9",
    "XWMA",
    "Vorbis",
    "FADPCM",
    "Opus",
];
const FSB5_RATES: [i32; 11] = [4000, 8000, 11000, 11025, 16000, 22050, 24000, 32000, 44100, 48000, 96000];
const FSB5_CHANNELS: [i32; 4] = [1, 2, 6, 8];

impl Sample {
    pub fn has_data(&self) -> bool {
        self.data_size != Some(0) && self.sample_count > 0
    }

    pub fn seconds(&self) -> f64 {
        if self.sample_rate > 0 {
            f64::from(self.sample_count) / f64::from(self.sample_rate)
        } else {
            0.0
        }
    }
}

impl<'a> FsbFile<'a> {
    pub fn looks_like_fsb(data: &[u8]) -> bool {
        data.starts_with(b"FSB4") || data.starts_with(b"FSB5")
    }

    /// Fails for data that is neither a bank nor decrypts to one with a known key.
    pub fn read(data: &'a [u8]) -> Result<Self> {
        let was_encrypted = !Self::looks_like_fsb(data);
        let bytes = if was_encrypted {
            let decrypted = Self::try_decrypt(data);
            decrypted.ok_or_else(|| Error::invalid_data("Not an FSB4/FSB5 bank, and no known key decrypts it."))?.into()
        } else {
            Cow::Borrowed(data)
        };
        let (version, codec, samples) = if bytes[3] == b'5' {
            let (codec, samples) = read_fsb5(Data(&bytes))?;
            ("FSB5", codec, samples)
        } else {
            let samples = read_fsb4(Data(&bytes))?;
            ("FSB4", samples.first().map(|s| s.codec.clone()).unwrap_or_default(), samples)
        };
        Ok(Self { version, codec, was_encrypted, samples, bytes })
    }

    /// `None` if no key gives a bank.
    pub fn try_decrypt(data: &[u8]) -> Option<Vec<u8>> {
        KEYS.into_iter().find_map(|key| {
            let decrypted = data.iter().zip(key.iter().cycle()).map(|(b, k)| b.reverse_bits() ^ k);
            let start: Vec<u8> = decrypted.clone().take(4).collect();
            Self::looks_like_fsb(&start).then(|| decrypted.collect())
        })
    }
}

fn read_fsb5(d: Data) -> Result<(Arc<str>, Vec<Sample>)> {
    let header_size = if d.i32(4)? == 0 { 0x40 } else { 0x3C };
    let count = d.i32(8)?;
    let samples_size = d.i32(12)?;
    let names_size = d.i32(16)?;
    let data_size = d.i32(20)?;
    let mode = d.i32(24)?;
    let codec = usize::try_from(mode).ok().and_then(|mode| FSB5_CODECS.get(mode));
    let codec: Arc<str> = codec.map_or_else(|| format!("Codec {mode}").into(), |&codec| codec.into());

    let mut samples = Vec::new();
    let mut offsets = Vec::new();
    let mut pos = header_size;
    for _ in 0..count {
        let v = d.u64(pos)?;
        pos += 8;
        let mut sample = Sample {
            name: None,
            sample_rate: FSB5_RATES.get((v >> 1 & 0xF) as usize).copied().unwrap_or(0),
            channels: FSB5_CHANNELS[(v >> 5 & 3) as usize],
            sample_count: (v >> 34 & 0x3FFFFFFF) as u32,
            loop_start: None,
            loop_end: None,
            codec: codec.clone(),
            data_size: None,
        };
        offsets.push(((v >> 7 & 0x7FFFFFF) << 5) as i64);

        let mut has_more = v & 1 != 0;
        while has_more {
            let chunk = d.u32(pos)?;
            pos += 4;
            has_more = chunk & 1 != 0;
            let size = i64::from(chunk >> 1 & 0xFFFFFF);
            match chunk >> 25 {
                1 => sample.channels = d.u8(pos)?.into(),
                2 => sample.sample_rate = d.i32(pos)?,
                3 => {
                    sample.loop_start = Some(d.u32(pos)?);
                    sample.loop_end = if size >= 8 { Some(d.u32(pos + 4)?) } else { None };
                }
                _ => {}
            }
            pos += size;
        }
        samples.push(sample);
    }

    // The data of a sample ends where that of the next one starts
    let ends = offsets.iter().skip(1).copied().chain([data_size.into()]);
    for ((sample, start), end) in samples.iter_mut().zip(&offsets).zip(ends) {
        sample.data_size = Some(end - start);
    }

    if names_size > 0 {
        let table = header_size + i64::from(samples_size);
        for (sample, name) in samples.iter_mut().zip(d.names(count, table, table, d.len())?) {
            sample.name = Some(name);
        }
    }
    Ok((codec, samples))
}

fn read_fsb4(d: Data) -> Result<Vec<Sample>> {
    let count = d.i32(4)?;
    let mode = d.i32(20)?;
    let mut samples = Vec::new();
    let mut pos = 0x30;
    for i in 0..count {
        if (i64::from(i) + 1) * 0x40 > d.len() * 4 {
            // A size of 0 leads back to the same sample
            return Err(Error::invalid_data(format!("The samples overlap at 0x{pos:X}.")));
        }
        // u16 size, char[30] name, u32 length, u32 compressed length, u32 loop start, u32 loop end, u32 mode,
        // i32 frequency, u16 volume, i16 pan, u16 priority, u16 channels, ...
        let size = i64::from(d.u16(pos)?);
        let codec = fsb4_codec(d.u32(pos + 0x30)?);
        let (loop_start, loop_end) = (d.u32(pos + 0x28)?, d.u32(pos + 0x2C)?);
        let loops = loop_start != 0 || loop_end != 0;
        let sample = Sample {
            name: Some(d.ascii(pos + 2, 30)?.trim_end_matches('\0').into()),
            sample_rate: d.i32(pos + 0x34)?,
            channels: d.u16(pos + 0x3E)?.into(),
            sample_count: d.u32(pos + 0x20)?,
            loop_start: loops.then_some(loop_start),
            loop_end: loops.then_some(loop_end),
            codec: codec.into(),
            data_size: Some(d.u32(pos + 0x24)?.into()),
        };
        pos += size;

        // With basic headers, every sample after the first has only its length and compressed length
        if mode & 2 != 0 {
            samples.push(sample);
            for j in 1..count {
                let first = &samples[0];
                let name = format!("{} #{j}", first.name.as_deref().unwrap_or_default()).into();
                samples.push(Sample {
                    name: Some(name),
                    sample_count: d.u32(pos)?,
                    loop_start: None,
                    loop_end: None,
                    data_size: None,
                    ..first.clone()
                });
                pos += 8;
            }
            break;
        }
        samples.push(sample);
    }
    Ok(samples)
}

/// From the FSOUND_* flags of a sample's mode.
fn fsb4_codec(mode: u32) -> &'static str {
    match mode {
        m if m & 0x200 != 0 => "MPEG",
        m if m & 0x400000 != 0 => "IMA ADPCM",
        m if m & 0x1000000 != 0 => "XMA",
        m if m & 0x2000000 != 0 => "GC ADPCM",
        m if m & 0x10 != 0 => "PCM8",
        _ => "PCM16",
    }
}
