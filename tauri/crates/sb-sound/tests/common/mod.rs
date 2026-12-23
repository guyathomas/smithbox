//! What the crate reads from a file, in the form the C# generator (tauri/parity-app, ScriptSoundFormats) notes it.

use sb_sound::*;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;

pub fn path(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", name].iter().collect()
}

pub fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The names of the files of a kind, without extension.
pub fn files(folder: &str) -> Vec<String> {
    let files = std::fs::read_dir(path(folder)).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> =
        files.filter_map(|file| file.strip_suffix(".bin").map(|name| format!("{folder}/{name}"))).collect();
    names.sort();
    names
}

pub fn hash(data: &[u8]) -> u32 {
    data.iter().fold(2166136261, |h, &b| (h ^ u32::from(b)).wrapping_mul(16777619))
}

/// Adds what is worked out from the fields to an object's JSON.
fn with(value: impl serde::Serialize, extra: Value) -> Value {
    let mut value = serde_json::to_value(value).unwrap();
    let (Value::Object(object), Value::Object(extra)) = (&mut value, extra) else { panic!("not an object") };
    object.extend(extra);
    value
}

fn list<T>(items: &[T], to_json: impl Fn(&T) -> Value) -> Value {
    items.iter().map(to_json).collect()
}

pub fn read(name: &str, data: &[u8]) -> Value {
    match name.split('/').next().unwrap() {
        "fsb" => FsbFile::read(data).map_or(Value::Null, |fsb| fsb_json(&fsb)),
        "fev" => json!({
            "file": FevFile::read(data).map_or(Value::Null, |fev| fev_json(&fev)),
            "bank_names": FevFile::read_bank_names(data),
            "strings": FevFile::read_strings(data).ok(),
        }),
        "bank" => bank_json(data),
        "wem" => {
            let header = WemHeader::read(data);
            let extra = |h: &WemHeader| {
                json!({
                    "approx_seconds": h.approx_seconds().to_bits() as i64,
                    "seconds": h.seconds().to_bits() as i64,
                    "seconds_exact": h.seconds_exact(),
                    "codec": h.codec(),
                })
            };
            json!({
                "header": header.map(|h| with(h, extra(&h))),
                "plugin_id": header.and_then(|h| h.plugin_id()).unwrap_or(0),
            })
        }
        "info" => SoundBanksInfo::read(data).map_or(Value::Null, |info| json!(info)),
        _ => panic!("{name} has no type"),
    }
}

fn fsb_json(fsb: &FsbFile) -> Value {
    let sample = |s: &Sample| {
        // In C#, -1 also says that there is none
        let data_size = s.data_size.filter(|&size| size != -1);
        with(s, json!({ "has_data": s.has_data(), "seconds": s.seconds().to_bits() as i64, "data_size": data_size }))
    };
    with(fsb, json!({ "samples": list(&fsb.samples, sample), "bytes": hash(&fsb.bytes) }))
}

fn fev_json(fev: &FevFile) -> Value {
    let waveform = |w: &Waveform| with(w, json!({ "file_stem": w.file_stem() }));
    let def = |def: &SoundDef| with(def, json!({ "waveforms": list(&def.waveforms, waveform) }));
    let banks = fev.bank_names.iter().map(|bank| &**bank).chain(["FRPG_C1070", "other"]);
    let events = banks.map(|bank| fev.events_for_bank(bank).map(|event| event.offset).collect::<Vec<_>>());
    with(
        fev,
        json!({
            "sound_defs": list(&fev.sound_defs, def),
            "events": list(&fev.events, |event| with(event, json!({ "complete": event.complete() }))),
            "events_for_bank": events.collect::<Vec<_>>(),
        }),
    )
}

fn bank_json(data: &[u8]) -> Value {
    let bank = WwiseBank::read(data);
    let file = bank.as_ref().map_or(Value::Null, |bank| {
        let media = |m: &Media| with(m, json!({ "data": m.data(data).ok().map(hash) }));
        let sound = |s: &Sound| {
            json!({
                "is_streamed": s.is_streamed(),
                "is_generated": s.is_generated(),
                "plugin_name": WwiseBank::plugin_name(s.plugin_id),
            })
        };
        let media = list(&bank.in_bank_media, media);
        with(bank, json!({ "in_bank_media": media, "sounds": list(&bank.sounds, |s| with(s, sound(s))) }))
    });
    let hirc = bank.map_or(Value::Null, |bank| match bank.hirc_body {
        Some(body) => WwiseHirc::read(data, body, bank.version).map_or(Value::Null, |hirc| hirc_json(&hirc)),
        None => "none".into(),
    });
    let written = replacements().into_iter().map(|wems| {
        let result = write_bank(data, &borrowed(&wems));
        result.map_or(Value::Null, |w| {
            json!({
                "size": w.bytes.len(),
                "hash": hash(&w.bytes),
                "media_replaced": w.media_replaced,
                "prefixes_replaced": w.prefixes_replaced,
                "sources_patched": w.sources_patched,
                "changed": w.changed(),
            })
        })
    });
    json!({ "file": file, "hirc": hirc, "written": written.collect::<Vec<_>>() })
}

fn hirc_json(hirc: &WwiseHirc) -> Value {
    let action = |a: &Action| with(a, json!({ "is_play": a.is_play(), "is_stop": a.is_stop() }));
    let actions: Map<_, _> = hirc.actions.iter().map(|(id, a)| (id.to_string(), action(a))).collect();
    let event = |event: &HircEvent| with(event, json!({ "media": hirc.event_media(event) }));
    with(hirc, json!({ "actions": actions, "events": list(&hirc.events, event) }))
}

/// A wem with its plug-in ID and the size of the streamed file it replaces.
pub type Wem = (Vec<u8>, u32, i32);

/// The same as in the generator.
pub fn replacements() -> [HashMap<u32, Wem>; 4] {
    let wem = |size: u32| (0..size).map(|i| (i * 7 + 1) as u8).collect::<Vec<_>>();
    [
        HashMap::new(),
        HashMap::from([(100, (wem(37), 0x00010001, 0))]),
        HashMap::from([
            (200, (wem(500), 0x00040001, 1000)),
            (300, (wem(5), 0x00140001, 0)),
            (400, (wem(90), 0x00020001, 10)),
            (999, (wem(3), 7, 0)),
        ]),
        (1..=6).map(|i| (i * 100, (wem(i * 25), i * 100, (i * 100 % 300) as i32))).collect(),
    ]
}

pub fn borrowed(wems: &HashMap<u32, Wem>) -> HashMap<u32, WwiseMediaReplacement<'_>> {
    wems.iter()
        .map(|(&id, (wem, plugin_id, old_streamed_size))| {
            let new = WwiseMediaReplacement { wem, plugin_id: *plugin_id, old_streamed_size: *old_streamed_size };
            (id, new)
        })
        .collect()
}
