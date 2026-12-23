use crate::data::{Budget, Data};
use sb_io::encoding::to_lower_invariant;
use sb_io::{Error, Result};
use serde::Serialize;
use std::borrow::Cow;
use std::collections::BTreeMap;

/// A Wwise bank (version 135 in ER, NR and AC6, 150 in DB_NT): its sounds (WEM), the sound objects that play them, and the
/// IDs of its events. [`WwiseHirc`](crate::WwiseHirc) reads what leads from one to the other.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct WwiseBank {
    pub version: u32,
    pub bank_id: u32,
    pub in_bank_media: Vec<Media>,
    pub sounds: Vec<Sound>,
    pub event_ids: Vec<u32>,
    pub bank_names: BTreeMap<u32, String>,
    /// The place of the HIRC chunk's body, for [`WwiseHirc::read`](crate::WwiseHirc::read).
    pub hirc_body: Option<usize>,
}

/// A wem in the bank, or the start of a streamed one. The place isn't checked: [`Media::data`] does that.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Media {
    pub id: u32,
    /// From the start of the file.
    pub offset: i64,
    pub size: i32,
}

/// A sound object of the HIRC chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Sound {
    pub id: u32,
    pub plugin_id: u32,
    /// 0 if the wem is in the bank, 1 if it is streamed and the bank has its start, 2 if it is streamed.
    pub stream_type: u8,
    /// The ID of the wem.
    pub source_id: u32,
    pub in_memory_size: u32,
}

impl Media {
    /// The wem in the bank's file. Fails if it isn't all there; for [`WemHeader`](crate::WemHeader) its start is enough.
    pub fn data<'a>(&self, bank: &'a [u8]) -> Result<&'a [u8]> {
        Data(bank).bytes(self.offset, self.size.into())
    }
}

impl Sound {
    pub fn is_streamed(&self) -> bool {
        self.stream_type != 0
    }

    /// Whether Wwise makes the sound itself (sine, silence, tone), so that it has no wem.
    pub fn is_generated(&self) -> bool {
        self.plugin_id & 0xFFFF == 2
    }
}

impl WwiseBank {
    pub fn read(data: &[u8]) -> Result<Self> {
        let d = Data(data);
        let mut bank = Self::default();
        let mut data_start = None;
        let mut budget = d.budget();
        for chunk in Chunks::new(d) {
            let Chunk { id, body, size } = chunk?;
            match &id {
                b"BKHD" => {
                    bank.version = d.u32(body)?;
                    bank.bank_id = d.u32(body + 4)?;
                }
                b"DIDX" => {
                    for entry in (0..size / 12).map(|i| body + i * 12) {
                        let (id, offset, size) = (d.u32(entry)?, d.i32(entry + 4)?.into(), d.i32(entry + 8)?);
                        bank.in_bank_media.push(Media { id, offset, size });
                    }
                }
                b"DATA" => data_start = Some(body),
                b"HIRC" => {
                    bank.hirc_body = Some(body as usize);
                    bank.read_hirc(d, body, &mut budget)?;
                }
                b"STID" => {
                    let mut at = body + 8;
                    for _ in 0..d.i32(body + 4)? {
                        let length = i64::from(d.u8(at + 4)?);
                        budget.take(5 + length, at)?;
                        bank.bank_names.insert(d.u32(at)?, d.ascii(at + 5, length)?);
                        at += 5 + length;
                    }
                }
                _ => {}
            }
        }

        // The entries are counted from the start of DATA, which comes after them
        match data_start {
            Some(start) => bank.in_bank_media.iter_mut().for_each(|media| media.offset += start),
            None => bank.in_bank_media.clear(),
        }
        Ok(bank)
    }

    fn read_hirc(&mut self, d: Data, body: i64, budget: &mut Budget) -> Result<()> {
        for object in Objects::new(d, body, i64::MAX, budget)? {
            let Object { kind, body, .. } = object?;
            let id = d.u32(body)?;
            if kind == 4 {
                self.event_ids.push(id);
            } else if kind == 2 {
                self.sounds.push(Sound {
                    id,
                    plugin_id: d.u32(body + 4)?,
                    stream_type: d.u8(body + 8)?,
                    source_id: d.u32(body + 9)?,
                    in_memory_size: d.u32(body + 13)?,
                });
            }
        }
        Ok(())
    }

    /// The codec a sound object's plug-in ID stands for.
    pub fn plugin_name(plugin_id: u32) -> Cow<'static, str> {
        match plugin_id {
            0x00010001 => "PCM".into(),
            0x00020001 => "ADPCM".into(),
            0x00040001 => "Vorbis".into(),
            0x00130001 | 0x00140001 => "Opus".into(),
            0x00640002 => "Sine (generated)".into(),
            0x00650002 => "Silence (generated)".into(),
            0x00660002 => "Tone (generated)".into(),
            _ => format!("Plugin 0x{plugin_id:08X}").into(),
        }
    }

    /// The ID Wwise gives a bank, an event or another object with a name: FNV-1 of the name in lowercase.
    pub fn hash(name: &str) -> u32 {
        // As in C#, only the lower half of each UTF-16 unit counts
        let bytes = to_lower_invariant(name).encode_utf16().map(|unit| unit as u8).collect::<Vec<_>>();
        continue_hash(2166136261, &bytes)
    }
}

/// FNV-1, from the hash of what comes before the bytes.
pub(crate) fn continue_hash(hash: u32, bytes: &[u8]) -> u32 {
    bytes.iter().fold(hash, |hash, &b| hash.wrapping_mul(16777619) ^ u32::from(b))
}

/// A chunk of a bank. The body is inside the data.
#[derive(Clone, Copy)]
pub(crate) struct Chunk {
    pub id: [u8; 4],
    pub body: i64,
    pub size: i64,
}

/// The chunks of a bank, up to the zeros at the end that about half the banks have.
pub(crate) struct Chunks<'a> {
    data: Data<'a>,
    /// Where the next chunk starts. After the last one, where the zeros or the few bytes that are left do.
    pub position: i64,
}

impl<'a> Chunks<'a> {
    pub fn new(data: Data<'a>) -> Self {
        Self { data, position: 0 }
    }
}

impl Iterator for Chunks<'_> {
    type Item = Result<Chunk>;

    fn next(&mut self) -> Option<Self::Item> {
        let at = self.position;
        let header = self.data.bytes(at, 8).ok()?;
        let (id, size) = header.split_first_chunk::<4>()?;
        if id == &[0; 4] {
            return None;
        }
        let size = i64::from(i32::from_le_bytes(size.try_into().ok()?));
        let body = at + 8;
        if size < 0 || body + size > self.data.len() {
            // Nothing after it can be found
            self.position = self.data.len();
            return Some(Err(Error::invalid_data(format!("Bad chunk at 0x{at:X}"))));
        }
        self.position = body + size;
        Some(Ok(Chunk { id: *id, body, size }))
    }
}

/// An object of a HIRC chunk. Neither end is checked to be in the data.
pub(crate) struct Object {
    pub kind: u8,
    /// Where the object's ID is.
    pub body: i64,
    pub end: i64,
}

/// The objects of a HIRC chunk: i32 count, then for each u8 type, i32 size and the body.
pub(crate) struct Objects<'a, 'b> {
    data: Data<'a>,
    position: i64,
    limit: i64,
    left: i32,
    /// For all the HIRC chunks of a file. A size can be negative, and lead back to the same objects, and those of several
    /// chunks can be in the same place.
    budget: &'b mut Budget,
}

impl<'a, 'b> Objects<'a, 'b> {
    /// Ends early where not even the start of an object fits before the limit.
    pub fn new(data: Data<'a>, body: i64, limit: i64, budget: &'b mut Budget) -> Result<Self> {
        Ok(Self { data, position: body + 4, limit, left: data.i32(body)?, budget })
    }

    fn read(&mut self) -> Result<Object> {
        let size = self.data.i32(self.position + 1)?;
        let body = self.position + 5;
        let end = body + i64::from(size);
        self.budget.take(5 + (end.min(self.data.len()) - body).max(0), self.position)?;
        Ok(Object { kind: self.data.u8(self.position)?, body, end })
    }
}

impl Iterator for Objects<'_, '_> {
    type Item = Result<Object>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.left <= 0 || self.position + 5 > self.limit {
            return None;
        }
        self.left -= 1;
        let object = self.read();
        match &object {
            Ok(object) => self.position = object.end,
            Err(_) => self.left = 0,
        }
        Some(object)
    }
}
