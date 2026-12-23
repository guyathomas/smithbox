use crate::data::Data;
use crate::names::file_stem;
use regex::Regex;
use sb_io::{Error, Result};
use serde::Serialize;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, LazyLock};

/// An FMOD Designer event project, in one of two forms:
///
/// - RIFF FEV (0x00450000: DS2S, BB, DS3, SDT, half of DS2), whose names are in a string table (STRR) and whose events are
///   in its LGCY chunk.
/// - FEV1 (0x003D0000: DS1, DS1R, the other half of DS2, two files of BB), the same events with the names among them.
///
/// Only what the Sound Editor needs is read. The format isn't fully known, so the parts are found by their shape:
///
/// - Sound definitions: u32 count, then for each a name, u32 property index and u32 waveform count, and for each waveform
///   u32 type, u32 weight, a path, the bank, u32 sample index and u32 length in ms.
/// - Events: u32 8, a name, a GUID and a property block, then u32 layer count and the first layer. The later layers follow
///   envelopes of unknown size, so they are searched for.
///
/// Where an event has several sound instances in a layer, only the first is read.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct FevFile {
    /// The string table of a RIFF FEV.
    pub strings: Vec<Arc<str>>,
    pub sound_defs: Vec<SoundDef>,
    pub events: Vec<FevEvent>,
    /// Why nothing, or no sound definitions, could be read.
    pub error: Option<String>,
    /// Whether it is an FEV1.
    pub legacy: bool,
    /// The project's sample banks (file names without extension). One for each bank file, except in DS2S's shared projects
    /// (frpg2_c1 has frpg2_c1000, frpg2_c1010...).
    pub bank_names: Vec<Arc<str>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SoundDef {
    pub name: Arc<str>,
    pub property_index: i32,
    pub waveforms: Vec<Waveform>,
}

/// A sample that a sound definition can play.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Waveform {
    pub weight: i32,
    pub path: String,
    /// The place in [`FevFile::bank_names`]. -1 in an FEV1, which has the bank's name here.
    pub bank: i32,
    /// `None` if the bank isn't in the list.
    pub bank_name: Option<Arc<str>>,
    /// The sample's place in the bank.
    pub index: i32,
    pub length_ms: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FevEvent {
    pub name: Arc<str>,
    /// From the start of the LGCY chunk, or of the file in an FEV1. Tells events of the same name apart.
    pub offset: usize,
    /// 0 if the first layer couldn't be read.
    pub layer_count: i32,
    pub first_layer_instances: i32,
    /// The sound definitions the event's layers play, each once and that of the first layer first. They are in range.
    pub def_indices: Vec<usize>,
    /// The number of layers that were found.
    pub layers_found: i32,
    /// Whether a layer has more sound instances than the one that is read.
    pub partial: bool,
}

/// As in C#, a line feed at the end is let through.
static EVENT_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z][0-9]{9,10}\n?$").unwrap());

static LANGUAGE: LazyLock<Regex> = LazyLock::new(|| {
    let languages = "ded|eng|enu|esa|ese|frf|iti|jaj|ptb|kok|zht|zhs|rur|plp|ara|thth";
    Regex::new(&format!(r"^(.+)_(?i-u:{languages})\n?$")).unwrap()
});

/// From the start of a RIFF event to its layer count.
const EVENT_SIZE: i64 = 0xA8;
/// From the end of an FEV1 event's GUID to its layer count.
const LEGACY_EVENT_BLOCK: i64 = 0x84;
const LAYER_HEADER_SIZE: i64 = 20;

impl Waveform {
    /// The file name without its folder and extension, as the sample is called in the bank.
    pub fn file_stem(&self) -> &str {
        file_stem(&self.path)
    }
}

impl FevEvent {
    /// Whether every layer was found and read whole.
    pub fn complete(&self) -> bool {
        self.layer_count > 0 && self.layers_found == self.layer_count && !self.partial
    }
}

impl FevFile {
    /// A file that isn't an event project, or whose chunks aren't found, gives an empty one with an
    /// [`error`](Self::error). A damaged string table fails.
    pub fn read(data: &[u8]) -> Result<Self> {
        let d = Data(data);
        if data.len() >= 8 && d.is_at(0, "FEV1") {
            return Self::read_legacy(d);
        }
        let mut fev = Self::default();
        if data.len() < 12 || !d.is_at(0, "RIFF") || !d.is_at(8, "FEV ") {
            fev.error = Some("Not an FMOD event project (RIFF FEV or FEV1)".to_owned());
            return Ok(fev);
        }
        let Chunks { strr: Some(strr), lgcy: Some(lgcy) } = find_chunks(d)? else {
            fev.error = Some("No STRR or LGCY chunk".to_owned());
            return Ok(fev);
        };

        fev.strings = read_strings(d, strr)?;
        fev.bank_names = read_banks(d, lgcy.clone());
        match fev.read_sound_defs(d, lgcy.clone()) {
            Some(defs) => fev.sound_defs = defs,
            None => fev.error = Some("Sound definitions: table not found".to_owned()),
        }
        for waveform in fev.sound_defs.iter_mut().flat_map(|def| &mut def.waveforms) {
            let bank = usize::try_from(waveform.bank).ok().and_then(|bank| fev.bank_names.get(bank));
            waveform.bank_name = bank.cloned();
        }
        fev.read_events(d, lgcy)?;
        Ok(fev)
    }

    fn read_legacy(d: Data) -> Result<Self> {
        let range = 8..d.len();
        let mut fev = Self { legacy: true, bank_names: read_banks(d, range.clone()), ..Self::default() };
        match read_legacy_sound_defs(d, range.clone()) {
            Some(defs) => fev.sound_defs = defs,
            None => fev.error = Some("Sound definitions: table not found".to_owned()),
        }
        fev.read_legacy_events(d, range)?;
        Ok(fev)
    }

    /// Whether a name is one the games' events have, such as c107001001. The string table has names of other things too.
    pub fn is_event_name(name: &str) -> bool {
        EVENT_NAME.is_match(name)
    }

    /// The bank a language's bank belongs to (BB sprj_c1020_eng: sprj_c1020, SDT vm10_enu: vm10). Such banks have no
    /// project: that of the first bank plays them, with the language chosen by the game.
    pub fn language_base(bank: &str) -> Option<&str> {
        LANGUAGE.captures(bank).and_then(|c| c.get(1)).map(|base| base.as_str())
    }

    /// Only the project's banks, for a list of a game's projects. Empty if it isn't a project.
    pub fn read_bank_names(data: &[u8]) -> Vec<Arc<str>> {
        let d = Data(data);
        if data.len() >= 8 && d.is_at(0, "FEV1") {
            return read_banks(d, 8..d.len());
        }
        if data.len() < 12 || !d.is_at(0, "RIFF") {
            return Vec::new();
        }
        // LGCY is near the start
        let start = &data[..data.len().min(0x4000)];
        let Some(at) = start.windows(4).position(|window| window == b"LGCY") else { return Vec::new() };
        let body = at as i64 + 8;
        let Ok(size) = d.i32(body - 4) else { return Vec::new() };
        read_banks(d, body..d.len().min(body + i64::from(size)))
    }

    /// Only the string table of a RIFF FEV, which has the names of its events and more. Empty for other files.
    pub fn read_strings(data: &[u8]) -> Result<Vec<Arc<str>>> {
        let d = Data(data);
        if data.len() < 12 || !d.is_at(0, "RIFF") {
            return Ok(Vec::new());
        }
        find_chunks(d)?.strr.map_or_else(|| Ok(Vec::new()), |strr| read_strings(d, strr))
    }

    /// The events that play something in a bank, for a project with several banks. Without those whose waveforms couldn't
    /// be read.
    pub fn events_for_bank<'a>(&'a self, bank: &'a str) -> impl Iterator<Item = &'a FevEvent> {
        let is_in_bank =
            |waveform: &Waveform| waveform.bank_name.as_ref().is_some_and(|b| b.eq_ignore_ascii_case(bank));
        self.events.iter().filter(move |event| {
            let mut defs = event.def_indices.iter().filter_map(|&def| self.sound_defs.get(def));
            defs.any(|def| def.waveforms.iter().any(is_in_bank))
        })
    }

    fn read_sound_defs(&self, d: Data, range: Range<i64>) -> Option<Vec<SoundDef>> {
        let looks_right = |q: i64| -> Result<bool> {
            // One definition, whose first waveform has a path
            let size = i64::from(d.i32(q + 24)?);
            Ok(is_def_count(d.i32(q)?)
                && self.string(d.i32(q + 4)?).is_some()
                && (1..=4096).contains(&d.i32(q + 12)?)
                && d.i32(q + 16)? == 0
                && (0..=100_000).contains(&d.i32(q + 20)?)
                && (2..=1024).contains(&size)
                && q + 28 + size <= range.end
                && d.u8(q + 28 + size - 1)? == 0
                && is_printable(d.bytes(q + 28, size - 1)?))
        };
        let places = (range.start..=range.end - 32).filter(|&q| looks_right(q).unwrap_or(false));
        find_sound_defs(d, places, |p| self.read_sound_def(d, p, range.end))
    }

    fn string(&self, index: i32) -> Option<&Arc<str>> {
        self.strings.get(usize::try_from(index).ok()?)
    }

    fn read_sound_def(&self, d: Data, mut p: i64, end: i64) -> Result<(SoundDef, i64)> {
        let name = self.string(d.i32(p)?).ok_or_else(not_a_table)?.clone();
        let property_index = d.i32(p + 4)?;
        let count = waveform_count(d.i32(p + 8)?)?;
        p += 12;
        let mut waveforms = Vec::new();
        for _ in 0..count {
            let kind = d.i32(p)?;
            let weight = d.i32(p + 4)?;
            let size = i64::from(d.i32(p + 8)?);
            p += 12;
            if kind != 0 || !(1..=1024).contains(&size) || p + size > end || d.u8(p + size - 1)? != 0 {
                return Err(not_a_table());
            }
            let path = d.ascii(p, size - 1)?;
            p += size;
            let (bank, index, length_ms) = (d.i32(p)?, d.i32(p + 4)?, d.i32(p + 8)?);
            p += 12;
            waveforms.push(Waveform { weight, path, bank, bank_name: None, index, length_ms });
        }
        if p > end {
            return Err(not_a_table());
        }
        Ok((SoundDef { name, property_index, waveforms }, p))
    }

    fn read_events(&mut self, d: Data, range: Range<i64>) -> Result<()> {
        let is_event: Vec<bool> = self.strings.iter().map(|name| Self::is_event_name(name)).collect();
        let mut starts = Vec::new();
        let mut q = range.start;
        while q + 0xC0 <= range.end {
            let is_start = d.i32(q)? == 8
                && usize::try_from(d.i32(q + 4)?).is_ok_and(|name| is_event.get(name).copied().unwrap_or(false));
            if is_start {
                starts.push(q);
                q += 0x10;
            }
            q += 1;
        }

        for (i, &q) in starts.iter().enumerate() {
            let next = starts.get(i + 1).copied().unwrap_or(range.end);
            let name = self.string(d.i32(q + 4)?).ok_or_else(not_a_table)?.clone();
            let mut event = FevEvent::new(name, q - range.start);
            event.read_layers(d, q + EVENT_SIZE, next, self.sound_defs.len())?;
            self.events.push(event);
        }
        Ok(())
    }

    /// An event is known by a name of the usual form, or by a layer header in the right place.
    fn read_legacy_events(&mut self, d: Data, range: Range<i64>) -> Result<()> {
        struct Start {
            at: i64,
            layers: i64,
            name: String,
            has_layer: bool,
        }

        let defs = self.sound_defs.len();
        let mut starts: Vec<Start> = Vec::new();
        let mut q = range.start;
        while q + 8 <= range.end {
            let at = q;
            q += 1;
            if d.i32(at)? != 8 {
                continue;
            }
            let Some((name, guid)) = inline_string(d, at + 4, range.end) else { continue };
            let layers = guid + 16 + LEGACY_EVENT_BLOCK;
            if name.contains('/') || layers + 24 > range.end {
                continue;
            }
            let has_layer = (1..=64).contains(&d.i32(layers)?)
                && LayerHeader::read(d, layers + 4, range.end, defs, false)?.is_some();
            if has_layer || Self::is_event_name(&name) {
                starts.push(Start { at, layers, name, has_layer });
                q = layers;
            }
        }

        let ends: Vec<i64> = starts.iter().skip(1).map(|start| start.at).chain([range.end]).collect();
        for (start, next) in starts.into_iter().zip(ends) {
            let mut event = FevEvent::new(start.name.into(), start.at);
            if start.has_layer {
                event.read_layers(d, start.layers, next, defs)?;
            }
            self.events.push(event);
        }
        Ok(())
    }
}

impl FevEvent {
    fn new(name: Arc<str>, offset: i64) -> Self {
        Self {
            name,
            offset: offset as usize,
            layer_count: 0,
            first_layer_instances: 0,
            def_indices: Vec::new(),
            layers_found: 0,
            partial: false,
        }
    }

    /// Reads the layer count and the first layer, and looks for the others before the next event.
    fn read_layers(&mut self, d: Data, at: i64, next: i64, defs: usize) -> Result<()> {
        let count = d.i32(at)?;
        if !(1..=64).contains(&count) {
            return Ok(());
        }
        let mut x = at + 4;
        let Some(first) = LayerHeader::read(d, x, next, defs, false)? else { return Ok(()) };
        self.layer_count = count;
        self.first_layer_instances = first.instances;
        self.add_layer(first);

        x += LAYER_HEADER_SIZE;
        while x + LAYER_HEADER_SIZE <= next && self.layers_found < count {
            match LayerHeader::read(d, x, next, defs, true)? {
                Some(layer) => {
                    self.add_layer(layer);
                    x += LAYER_HEADER_SIZE;
                }
                None => x += 1,
            }
        }
        Ok(())
    }

    fn add_layer(&mut self, layer: LayerHeader) {
        self.layers_found += 1;
        self.partial |= layer.instances > 1;
        if !self.def_indices.contains(&layer.def) {
            self.def_indices.push(layer.def);
        }
    }
}

/// A layer, up to the volume of its first sound instance.
struct LayerHeader {
    instances: i32,
    def: usize,
}

impl LayerHeader {
    /// `None` if the values aren't those of a layer: u16 flags, i16 priority, u16 parameter, u16 instance count, u16
    /// envelope count, then of the first instance u16 definition, f32 start (always 0) and f32 volume.
    ///
    /// The volume is 1 but for some events (0.99 and the like). When searching, only 1 counts, or parts of envelopes would
    /// be taken for layers.
    fn read(d: Data, x: i64, limit: i64, defs: usize, searching: bool) -> Result<Option<Self>> {
        if x + LAYER_HEADER_SIZE > limit {
            return Ok(None);
        }
        let (instances, def) = (d.u16(x + 6)?, usize::from(d.u16(x + 10)?));
        let volume = d.f32(x + 16)?;
        let is_layer = d.u16(x)? < 0x20
            && (-1..=256).contains(&d.i16(x + 2)?)
            && (1..=256).contains(&instances)
            && d.u16(x + 8)? <= 64
            && def < defs
            && d.u32(x + 12)? == 0
            && if searching { volume == 1.0 } else { (0.0..=1.0).contains(&volume) };
        Ok(is_layer.then(|| Self { instances: instances.into(), def }))
    }
}

#[derive(Default)]
struct Chunks {
    strr: Option<Range<i64>>,
    lgcy: Option<Range<i64>>,
}

/// Finds the chunks in a RIFF file and its lists. In a list, the first chunk that doesn't fit ends it.
fn find_chunks(d: Data) -> Result<Chunks> {
    let mut chunks = Chunks::default();
    // Where the next chunk of each open list is, and where the list ends
    let mut lists = vec![(12, d.len())];
    while let Some((next, list_end)) = lists.last_mut() {
        let at = *next;
        let body = at + 8;
        if body > *list_end {
            lists.pop();
            continue;
        }
        let size = i64::from(d.i32(at + 4)?);
        let end = body + size;
        if size < 0 || end > *list_end {
            lists.pop();
            continue;
        }
        *next = end + (size & 1);
        match d.bytes(at, 4)? {
            b"LIST" => lists.push((body + 4, end)),
            b"STRR" => chunks.strr = Some(body..end),
            b"LGCY" => chunks.lgcy = Some(body..end),
            _ => {}
        }
    }
    Ok(chunks)
}

fn read_strings(d: Data, strr: Range<i64>) -> Result<Vec<Arc<str>>> {
    let count = d.i32(strr.start)?;
    let table = strr.start + 4;
    d.names(count, table, table + i64::from(count) * 4, strr.end)
}

/// The bank list is near the start: the first place with a bank, and those that follow it.
fn read_banks(d: Data, range: Range<i64>) -> Vec<Arc<str>> {
    let limit = range.end.min(range.start + 0x400);
    let first = (range.start..=limit - 24).find_map(|q| read_bank(d, q, range.end).ok().flatten());
    let banks = std::iter::successors(first, |(_, next)| read_bank(d, *next, range.end).ok().flatten());
    banks.map(|(name, _)| name.into()).collect()
}

/// A bank and where it ends: u32 mode (one bit), u32 small number (10), then hashes of 8 bytes, each followed by a u32 in
/// a RIFF FEV (BB's language banks have one for each language), then the name.
fn read_bank(d: Data, q: i64, end: i64) -> Result<Option<(String, i64)>> {
    if q + 24 > end {
        return Ok(None);
    }
    let mode = d.u32(q)?;
    if !(0x10..=0x10000).contains(&mode) || !mode.is_power_of_two() || !(1..=64).contains(&d.u32(q + 4)?) {
        return Ok(None);
    }
    let is_name = |(name, _): &(String, i64)| {
        name.len() >= 2 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    let mut p = q + 8;
    for _ in 0..32 {
        if p + 12 > end {
            break;
        }
        let name = |at| inline_string(d, at, end).filter(is_name);
        if let Some(bank) = name(p + 8).or_else(|| name(p + 12)) {
            return Ok(Some(bank));
        }
        p += 12;
    }
    Ok(None)
}

/// A string and where it ends: u32 length with the terminator, then printable characters.
fn inline_string(d: Data, at: i64, end: i64) -> Option<(String, i64)> {
    if at + 4 > end {
        return None;
    }
    let size = i64::from(d.i32(at).ok()?);
    let next = at + 4 + size;
    if !(2..=1024).contains(&size) || next > end {
        return None;
    }
    let (&terminator, text) = d.bytes(at + 4, size).ok()?.split_last()?;
    (terminator == 0 && is_printable(text)).then(|| (String::from_utf8_lossy(text).into_owned(), next))
}

fn is_printable(text: &[u8]) -> bool {
    text.iter().all(|b| (0x20..0x7F).contains(b))
}

/// The first table of sound definitions from the places given: i32 count, then the definitions. Each is read by its place,
/// which also gives the place of the next.
fn find_sound_defs(
    d: Data,
    mut places: impl Iterator<Item = i64>,
    read: impl Fn(i64) -> Result<(SoundDef, i64)>,
) -> Option<Vec<SoundDef>> {
    // How many definitions follow each other from a place, up to one that can't be read. In a damaged table every definition
    // can look like the start of another, which breaks off at the same place
    let mut followed_by = HashMap::new();
    places.find_map(|start| {
        let count = d.i32(start).ok()?;
        let (mut defs, mut passed) = (Vec::new(), Vec::new());
        let mut place = start + 4;
        for left in (1..=count).rev() {
            let known = followed_by.get(&place).copied().filter(|&readable| readable < left);
            passed.push(place);
            match known.map_or_else(|| read(place).map_err(|_| 0), Err) {
                Ok((def, next)) => {
                    defs.push(def);
                    place = next;
                }
                Err(readable) => {
                    followed_by.extend(passed.into_iter().rev().zip(readable..));
                    return None;
                }
            }
        }
        Some(defs)
    })
}

fn read_legacy_sound_defs(d: Data, range: Range<i64>) -> Option<Vec<SoundDef>> {
    let looks_right = |q: i64| {
        if !is_def_count(d.i32(q).ok()?) {
            return None;
        }
        let (name, next) = inline_string(d, q + 4, range.end)?;
        let count = d.i32(next + 4).ok()?;
        (name.starts_with('/') && next + 12 <= range.end && (0..=4096).contains(&count)).then_some(())
    };
    let places = (range.start..=range.end - 32).filter(|&q| looks_right(q).is_some());
    find_sound_defs(d, places, |r| read_legacy_sound_def(d, r, range.end))
}

fn read_legacy_sound_def(d: Data, mut r: i64, end: i64) -> Result<(SoundDef, i64)> {
    let string = |r: &mut i64| {
        let (text, next) = inline_string(d, *r, end).ok_or_else(not_a_table)?;
        *r = next;
        Ok::<_, Error>(text)
    };
    let name = string(&mut r)?.into();
    let property_index = d.i32(r)?;
    let count = waveform_count(d.i32(r + 4)?)?;
    r += 8;
    let mut waveforms = Vec::new();
    for _ in 0..count {
        let kind = d.i32(r)?;
        let weight = d.i32(r + 4)?;
        r += 8;
        if kind != 0 {
            return Err(not_a_table());
        }
        let path = string(&mut r)?;
        let bank_name = Some(string(&mut r)?.into());
        let (index, length_ms) = (d.i32(r)?, d.i32(r + 4)?);
        r += 8;
        waveforms.push(Waveform { weight, path, bank: -1, bank_name, index, length_ms });
    }
    if r > end {
        return Err(not_a_table());
    }
    Ok((SoundDef { name, property_index, waveforms }, r))
}

fn is_def_count(count: i32) -> bool {
    (1..=200_000).contains(&count)
}

fn waveform_count(count: i32) -> Result<i32> {
    if (0..=4096).contains(&count) {
        Ok(count)
    } else {
        Err(not_a_table())
    }
}

/// Only tells that the table must be somewhere else.
fn not_a_table() -> Error {
    Error::invalid_data("Not a table of sound definitions")
}
