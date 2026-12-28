//! Source archives hold compressed single-texture TPFs. Keep their encoded bytes until
//! needed, especially for areas that are only consulted to fill a few missing names.
use super::super::game::{stem, Game};
use super::codec::to_pc;
use sb_assets::tpf::{Texture, Tpf};
use sb_containers::read_file;
use sb_contract::{Result, TaskContext};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Sources(BTreeMap<String, Source>);

enum Source {
    Packed(Vec<u8>),
    Loose(Box<Texture>),
}

fn area_file<'a>(path: &'a str, ext: &str) -> Option<(&'a str, &'a str)> {
    let (area, file) = path.strip_prefix("/map/")?.split_once('/')?;
    if area.len() != 3 || !area.starts_with('m') || !area[1..].bytes().all(|b| b.is_ascii_digit()) || file.contains('/')
    {
        return None;
    }
    Some((area, file.strip_suffix(ext)?))
}

fn split(path: &str) -> Option<&str> {
    let (area, stem) = area_file(path, ".tpfbhd")?;
    let (base, n) = stem.rsplit_once('_')?;
    let name = base.strip_suffix("dlc").unwrap_or(base);
    (name.len() == 3
        && name.starts_with('m')
        && name[1..].bytes().all(|b| b.is_ascii_digit())
        && n.len() == 4
        && n.bytes().all(|b| b.is_ascii_digit()))
    .then_some(area)
}

impl Sources {
    pub fn size(&self) -> usize {
        self.0.len()
    }
    pub fn get(&self, name: &str) -> Result<Option<Texture>> {
        Ok(match self.0.get(&name.to_lowercase()) {
            Some(Source::Packed(data)) => to_pc(read_file::<Tpf>(data)?.0, |_| {})?.textures.into_iter().next(),
            Some(Source::Loose(texture)) => Some((**texture).clone()),
            None => None,
        })
    }
    pub fn add(&mut self, tpf: Tpf) -> Result<()> {
        for texture in to_pc(tpf, |_| {})?.textures {
            self.0.entry(texture.name.to_lowercase()).or_insert_with(|| Source::Loose(Box::new(texture)));
        }
        Ok(())
    }

    pub fn for_area(cx: &TaskContext, input: &Game, id: &str) -> Result<Self> {
        let mut values = Self::default();
        let area = &id[..3];
        let folder = format!("/map/{area}/");
        for header in
            input.under(&folder).filter(|p| split(p) == Some(area) && p.starts_with(&format!("{folder}{area}")))
        {
            cx.check()?;
            for file in input.split(header)? {
                let Some(name) = file.name else { continue };
                values.0.entry(stem(&name).to_lowercase()).or_insert(Source::Packed(file.bytes));
            }
        }
        for path in input.under(&folder).filter(|p| area_file(p, ".tpf.dcx").is_some()) {
            cx.check()?;
            if let Some(bytes) = input.optional(path)? {
                values.add(input.decode(&bytes)?.0)?;
            }
        }
        Ok(values)
    }

    pub fn find_missing<'a>(
        &mut self,
        cx: &TaskContext,
        input: &Game,
        id: &str,
        names: impl Iterator<Item = &'a str>,
    ) -> Result<Vec<String>> {
        let mut wanted: BTreeSet<_> =
            names.map(str::to_lowercase).filter(|s| !s.is_empty() && !self.0.contains_key(s)).collect();
        let mut found = Vec::new();
        let area = &id[..3];
        let other = |folder: &str| folder != area;
        for path in input.under("/map/").filter(|p| split(p).is_some_and(other)) {
            if wanted.is_empty() {
                return Ok(found);
            }
            cx.check()?;
            for file in input.split(path)? {
                let Some(name) = file.name else { continue };
                let name = stem(&name).to_lowercase();
                if wanted.remove(&name) {
                    found.push(format!("{name}: found in {path}"));
                    self.0.insert(name, Source::Packed(file.bytes));
                }
            }
        }
        for path in input.under("/map/").filter(|p| area_file(p, ".tpf.dcx").is_some_and(|(folder, _)| other(folder))) {
            if wanted.is_empty() {
                break;
            }
            cx.check()?;
            let Some(bytes) = input.optional(path)? else { continue };
            let mut tpf = input.decode::<Tpf>(&bytes)?.0;
            tpf.textures.retain(|t| wanted.remove(&t.name.to_lowercase()));
            found.extend(tpf.textures.iter().map(|t| format!("{}: found in {path}", t.name)));
            self.add(tpf)?;
        }
        Ok(found)
    }
}
