//! BND3 and BND4, including nested archives through four inner layers.
//! A binder entry is identified by normalized path (unnamed entries by id)
//! and occurrence. Keep the earlier archive's order, metadata and compression.
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fmt::Write};

use ed_fx::merge::{free_id_for, is_sfx_binder, FxMerger};
use sb_containers::{read_file_with, unwrap_dcx, write_file, BinderFile, Bnd3, Bnd4, DcxType, ReadOptions};
use sb_contract::services::full_mod_merger::{FullModMerger, ModFile};
use sb_contract::{AppError, Result};
use sb_io::encoding::to_lower_invariant;

use super::{
    choices::{BinderSummary, Kind, Problem, Recorder},
    folders::Group,
    material,
    services::{plain, Engine, Member},
};

const MAX_NESTED: u32 = 4;

enum Binder {
    Three(Bnd3),
    Four(Bnd4),
}

impl Binder {
    fn open(bytes: &[u8], options: &ReadOptions) -> Result<Option<(Self, DcxType)>> {
        let (data, compression) = unwrap_dcx(bytes, options)?;
        let binder = match data.get(..4) {
            Some(b"BND3") => Self::Three(read_file_with(&data, options)?.0),
            Some(b"BND4") => Self::Four(read_file_with(&data, options)?.0),
            _ => return Ok(None),
        };
        Ok(Some((binder, compression)))
    }

    fn read(bytes: &[u8], options: &ReadOptions) -> Result<Self> {
        Self::open(bytes, options)?.map(|(b, _)| b).ok_or_else(|| AppError::invalid("Expected a binder"))
    }

    // ParamFullModAutoMerge.BinderDocument.Signature. The earlier header is used for all entries.
    // A different format can silently discard incoming names or IDs.
    fn same_signature(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Three(a), Self::Three(b)) => {
                a.version == b.version
                    && a.format == b.format
                    && a.big_endian == b.big_endian
                    && a.bit_big_endian == b.bit_big_endian
                    && a.unk18 == b.unk18
            }
            (Self::Four(a), Self::Four(b)) => {
                a.version == b.version
                    && a.format == b.format
                    && a.big_endian == b.big_endian
                    && a.bit_big_endian == b.bit_big_endian
                    && a.unicode == b.unicode
                    && a.extended == b.extended
                    && a.unk04 == b.unk04
                    && a.unk05 == b.unk05
            }
            _ => false,
        }
    }

    fn files(&self) -> &[BinderFile] {
        match self {
            Self::Three(b) => &b.files,
            Self::Four(b) => &b.files,
        }
    }

    fn files_mut(&mut self) -> &mut Vec<BinderFile> {
        match self {
            Self::Three(b) => &mut b.files,
            Self::Four(b) => &mut b.files,
        }
    }

    fn write(&self, mode: DcxType) -> Result<Vec<u8>> {
        Ok(match self {
            Self::Three(b) => write_file(b, mode)?,
            Self::Four(b) => write_file(b, mode)?,
        })
    }
}

fn name(file: &BinderFile) -> Option<String> {
    file.name
        .as_deref()
        .filter(|n| !n.trim().is_empty())
        .map(|n| n.replace('\\', "/").trim_start_matches('/').to_owned())
}

fn leaf(file: &BinderFile) -> &str {
    file.name.as_deref().and_then(|n| n.rsplit(['/', '\\']).next()).unwrap_or_default()
}

fn same(a: &BinderFile, b: &BinderFile) -> bool {
    a.id == b.id && a.flags == b.flags && a.compression_type == b.compression_type && a.bytes == b.bytes
}

type Key = (String, usize);

fn keys(files: &[BinderFile]) -> Vec<Key> {
    let mut seen = HashMap::new();
    files
        .iter()
        .map(|file| {
            let key = name(file)
                .map(|n| format!("name:{}", to_lower_invariant(&n)))
                .unwrap_or_else(|| format!("id:{}", file.id));
            let occurrence = seen.entry(key.clone()).or_insert(0);
            *occurrence += 1;
            (key, *occurrence)
        })
        .collect()
}

struct Base<'a> {
    entries: HashMap<Key, &'a BinderFile>,
    ids: HashMap<i32, Option<&'a BinderFile>>,
    names: HashMap<String, Option<&'a BinderFile>>,
}

impl<'a> Base<'a> {
    fn index(binder: Option<&'a Binder>) -> Self {
        let mut result = Self { entries: HashMap::new(), ids: HashMap::new(), names: HashMap::new() };
        if let Some(binder) = binder {
            for (key, file) in keys(binder.files()).into_iter().zip(binder.files()) {
                result.entries.insert(key, file);
                if file.id >= 0 {
                    result.ids.entry(file.id).and_modify(|item| *item = None).or_insert(Some(file));
                }
                if !leaf(file).is_empty() {
                    result
                        .names
                        .entry(leaf(file).to_ascii_lowercase())
                        .and_modify(|item| *item = None)
                        .or_insert(Some(file));
                }
            }
        }
        result
    }

    fn bytes(&self, key: &Key, file: &BinderFile) -> Option<&'a [u8]> {
        let file_name = leaf(file).to_ascii_lowercase();
        if plain(&file_name).ends_with(".tae") {
            if let Some(other) = self
                .ids
                .get(&file.id)
                .copied()
                .flatten()
                .filter(|item| plain(leaf(item)).to_ascii_lowercase().ends_with(".tae"))
            {
                return Some(&other.bytes);
            }
        }
        self.entries
            .get(key)
            .copied()
            .or_else(|| self.names.get(&file_name).copied().flatten())
            .map(|f| f.bytes.as_slice())
    }
}

struct Layer<'a> {
    engine: &'a Engine<'a>,
    relative: &'a str,
    source: &'a str,
    incoming: &'a str,
    prefix: &'a str,
    depth: u32,
}

impl Layer<'_> {
    fn kind(&self, path: &str) -> Option<Kind> {
        let key = plain(path).to_ascii_lowercase();
        let outer = plain(self.relative).to_ascii_lowercase();
        if self.depth == 0 && is_sfx_binder(&outer) && FxMerger.takes(path) {
            Some(Kind::Effect)
        } else if key.ends_with(".gparam") || key.ends_with(".fltparam") {
            Some(Kind::Gparam)
        } else if key.ends_with(".tae") {
            Some(Kind::TimeAct)
        } else if self.depth == 0
            && key.ends_with(".esd")
            && [".talkesdbnd", ".chresdbnd", ".menuesdbnd"].iter().any(|ext| outer.ends_with(ext))
        {
            Some(Kind::Esd)
        } else {
            None
        }
    }

    fn combine(
        &self,
        current: &mut Binder,
        other: Binder,
        vanilla: &Base<'_>,
        stats: &mut BinderSummary,
        choices: &mut Recorder,
    ) -> Result<()> {
        if !current.same_signature(&other) {
            return Err(AppError::invalid("Binder headers differ"));
        }
        let files = current.files_mut();
        let previous: HashMap<_, _> = keys(files).into_iter().zip(0usize..).collect();
        let fx = self.depth == 0 && is_sfx_binder(self.relative);
        let entries = match other {
            Binder::Three(b) => b.files,
            Binder::Four(b) => b.files,
        };
        for (key, mut incoming) in keys(&entries).into_iter().zip(entries) {
            self.engine.cx.check()?;
            let Some(&index) = previous.get(&key) else {
                if let Some(format) = fx.then(|| self.engine.effects()).flatten() {
                    let id = free_id_for(files, &incoming, format)?;
                    stats.renumbered += usize::from(id != incoming.id);
                    incoming.id = id;
                }
                files.push(incoming);
                stats.added += 1;
                continue;
            };
            let old = &mut files[index];
            if same(old, &incoming) {
                stats.identical += 1;
                continue;
            }
            let mut display = name(&incoming).unwrap_or_else(|| format!("[ID {}]", incoming.id));
            if key.1 > 1 {
                display = format!("{display} #{}", key.1);
            }
            let path = if self.prefix.is_empty() { display } else { format!("{} -> {display}", self.prefix) };
            let service_path = format!("{}/{}", self.relative, leaf(old));
            let base = vanilla.bytes(&key, old);
            if plain(leaf(old)).to_ascii_lowercase().ends_with(".matbin") {
                if let Some(bytes) = choices.attempt(&path, |choices| {
                    material::merge(&path, self.incoming, choices, &old.bytes, &incoming.bytes, &self.engine.options)
                }) {
                    old.bytes = bytes;
                    stats.materials += 1;
                    continue;
                }
            } else if let Some(kind) = self.kind(&service_path) {
                let member = Member { path: &service_path, internal: &path, kind, vanilla: base };
                let sources = [
                    ModFile { name: self.source, bytes: &old.bytes },
                    ModFile { name: self.incoming, bytes: &incoming.bytes },
                ];
                if let Some(bytes) = choices.attempt(&path, |choices| self.engine.semantic(member, &sources, choices)) {
                    old.bytes = bytes;
                    match kind {
                        Kind::Effect => stats.effects += 1,
                        Kind::Gparam => stats.gparams += 1,
                        Kind::Esd => stats.scripts += 1,
                        Kind::TimeAct => stats.events += 1,
                        _ => unreachable!(),
                    }
                    continue;
                }
            } else if self.depth < MAX_NESTED {
                let mut inner_stats = *stats;
                let merged = choices.attempt(&path, |choices| {
                    let options = &self.engine.options;
                    let Some((mut nested, mode)) = Binder::open(&old.bytes, options)? else { return Ok(None) };
                    let other = Binder::read(&incoming.bytes, options)?;
                    let vanilla = base.and_then(|b| Binder::read(b, options).ok());
                    let layer = Layer { depth: self.depth + 1, prefix: &path, ..*self };
                    layer.combine(&mut nested, other, &Base::index(vanilla.as_ref()), &mut inner_stats, choices)?;
                    nested.write(mode).map(Some)
                });
                if let Some(Some(bytes)) = merged {
                    old.bytes = bytes;
                    *stats = inner_stats;
                    stats.nested += 1;
                    continue;
                }
            }
            self.engine.cx.check()?;
            // Later choices cannot follow a different earlier entry merely because the lengths match.
            let describe = |f: &BinderFile| {
                let mut s = format!(
                    "ID {}, {} bytes, flags {}, {:?}, SHA-256 ",
                    f.id,
                    f.bytes.len(),
                    f.flags.bits(),
                    f.compression_type
                );
                for b in Sha256::digest(&f.bytes) {
                    write!(&mut s, "{b:02x}").unwrap();
                }
                s
            };
            if choices.later(Problem {
                inputs: None,
                kind: Kind::BinderEntry,
                path,
                source: self.incoming.into(),
                reason: "Different binder entries".into(),
                existing: describe(old),
                incoming: describe(&incoming),
                manual: None,
            }) {
                *old = incoming;
            }
        }
        Ok(())
    }
}

pub(super) fn merge(
    engine: &Engine<'_>,
    group: &Group,
    choices: &mut Recorder,
) -> Result<Option<(BinderSummary, Vec<u8>)>> {
    let first = &group.inputs[0];
    let Some((mut merged, mode)) = Binder::open(&first.read(engine.cx)?, &engine.options)? else { return Ok(None) };
    let vanilla = engine.vanilla(&group.relative, false)?.and_then(|bytes| Binder::read(&bytes, &engine.options).ok());
    let base = Base::index(vanilla.as_ref());
    let mut stats = BinderSummary::default();
    for next in &group.inputs[1..] {
        let other = Binder::read(&next.read(engine.cx)?, &engine.options)?;
        let layer = Layer {
            engine,
            relative: &group.relative,
            source: &first.path,
            incoming: &next.path,
            depth: 0,
            prefix: "",
        };
        layer.combine(&mut merged, other, &base, &mut stats, choices)?;
    }
    Ok(Some((stats, merged.write(mode)?)))
}
