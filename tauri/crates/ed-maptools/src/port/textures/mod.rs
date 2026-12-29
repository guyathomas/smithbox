//! AET packages and low-resolution twins for the MTD-based games.
pub mod codec;
mod pixels;
mod source;

use super::config::Config;
use super::game::{hex_digest, Game};
use super::manifest::Manifest;
pub use pixels::{channel, Specular};
use sb_assets::tpf::{Dds, Platform, Texture, Tpf};
use sb_contract::{AppError, Result};
use sha2::{Digest, Sha256};
pub use source::Sources;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Copy,
    MetalAlbedo { spec: String },
    Metallic { spec: String },
    Channel { weights: [f32; 3], curve: f32 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub source: String,
    pub kind: Kind,
}

pub type Jobs = BTreeMap<String, Job>;

impl Job {
    pub fn names(&self) -> impl Iterator<Item = &str> {
        let extra = match &self.kind {
            Kind::MetalAlbedo { spec } | Kind::Metallic { spec } => Some(spec.as_str()),
            _ => None,
        };
        std::iter::once(self.source.as_str()).chain(extra)
    }

    fn make(&self, name: &str, sources: &Sources, ramp: [f32; 2], template: (u8, u8)) -> Result<Option<Made>> {
        let scalar = |bytes: Vec<u8>, mean: f64| -> Result<Option<Made>> {
            Ok(Some(Made {
                texture: Texture::from_dds(name, template.0, template.1, bytes.into(), Platform::Pc)?,
                mean: Some(mean),
            }))
        };
        if let Kind::Metallic { spec } = &self.kind {
            let Some(spec) = Specular::load(sources, spec)? else { return Ok(None) };
            let (bytes, mean) = spec.mask(ramp)?;
            return scalar(bytes, mean);
        }
        let Some(src) = sources.get(&self.source)? else { return Ok(None) };
        let dds = match &self.kind {
            Kind::Copy => src.bytes,
            Kind::MetalAlbedo { spec } => {
                let Some(spec) = Specular::load(sources, spec)? else { return Ok(None) };
                spec.recolor(ramp, &src.bytes)?.into()
            }
            Kind::Channel { weights, curve } => {
                let (bytes, mean) = channel(&src.bytes, *weights, *curve)?;
                return scalar(bytes, mean);
            }
            Kind::Metallic { .. } => unreachable!(),
        };
        let texture = Texture::from_dds(name, codec::er_format(src.format), src.flags1, dds, Platform::Pc)?;
        Ok(Some(Made { texture, mean: None }))
    }
}

struct Made {
    texture: Texture,
    mean: Option<f64>,
}

pub fn template(output: &Game) -> Result<(Tpf, sb_containers::DcxType)> {
    const PREFERRED: &str = "/asset/aet/aet210/aet210_012.tpf.dcx";
    let path = if output.exists(PREFERRED) {
        PREFERRED
    } else {
        output
            .under("/asset/aet/aet")
            .find(|p| {
                p.rsplit('/').next().and_then(|s| s.strip_suffix(".tpf.dcx")).is_some_and(|s| {
                    s.len() == 10
                        && s.starts_with("aet")
                        && s.as_bytes()[6] == b'_'
                        && s.bytes().skip(3).enumerate().all(|(i, c)| i == 3 || c.is_ascii_digit())
                })
            })
            .map(String::as_str)
            .ok_or_else(|| AppError::not_found("No Elden Ring AET texture package to use as a template."))?
    };
    output.decode(&output.read(path)?)
}

pub fn container(stem: &str) -> Option<&str> {
    let name = stem.get(..10)?;
    let bytes = name.as_bytes();
    (bytes[..3].eq_ignore_ascii_case(b"aet")
        && bytes[6] == b'_'
        && bytes[3..6].iter().chain(&bytes[7..]).all(u8::is_ascii_digit))
    .then_some(name)
}

pub type Grouped<'a> = BTreeMap<&'a str, Vec<(&'a str, &'a Job)>>;
pub fn groups(jobs: &Jobs) -> Result<Grouped<'_>> {
    let mut grouped = BTreeMap::<_, Vec<_>>::new();
    for (aet, job) in jobs {
        let name = container(aet).ok_or_else(|| AppError::invalid(format!("Invalid AET name: {aet}")))?;
        grouped.entry(name).or_default().push((aet.as_str(), job));
    }
    Ok(grouped)
}

pub fn aet_path(name: &str, low: bool) -> Result<String> {
    if container(name) != Some(name) {
        return Err(AppError::invalid(format!("Invalid AET container: {name}")));
    }
    let container = name.to_ascii_lowercase();
    Ok(format!("/asset/aet/{}/{container}{}.tpf.dcx", &container[..6], if low { "_l" } else { "" }))
}

pub struct Package {
    pub full: Tpf,
    pub low: Tpf,
    pub warnings: Vec<String>,
    made: Vec<Made>,
}

pub fn build(template: &Tpf, config: &Config, sources: &Sources, jobs: &[(&str, &Job)]) -> Result<Package> {
    let blank = || Tpf { encoding: template.encoding, flag2: template.flag2, ..Default::default() };
    let mut result = Package { full: blank(), low: blank(), warnings: vec![], made: vec![] };
    let metal = template
        .textures
        .iter()
        .find(|t| t.name.to_ascii_lowercase().ends_with("_m"))
        .map_or((103, 0), |t| (t.format, t.flags1));
    for &(name, job) in jobs {
        let made = match job.make(name, sources, config.metallic_ramp, metal) {
            Ok(Some(texture)) => texture,
            Ok(None) => {
                result
                    .warnings
                    .push(format!("{name}: missing source texture {}", job.names().collect::<Vec<_>>().join(" / ")));
                continue;
            }
            Err(e) => {
                result.warnings.push(format!("{name}: cannot convert {} ({e})", job.source));
                continue;
            }
        };
        let texture = &made.texture;
        let cap = codec::cap(name);
        let data = codec::low_mips(&texture.bytes, cap)?.unwrap_or_else(|| {
            result.warnings.push(format!("{name}: cannot trim low-detail mips, using the full texture."));
            texture.bytes.clone()
        });
        let header = Dds::from_bytes(&data)?;
        if header.dw_width.max(header.dw_height) > cap as i32 {
            result.warnings.push(format!("{name}: too few mips to shrink to {cap}."));
        }
        result.low.textures.push(Texture::from_dds(
            &format!("{name}_l"),
            texture.format,
            texture.flags1,
            data,
            Platform::Pc,
        )?);
        result.full.textures.push(texture.clone());
        result.made.push(made);
    }
    Ok(result)
}

// In a PC TPF the writer derives type and mip count from the DDS. Include
// the remaining entry metadata, which can be edited independently.
fn digest(texture: &Texture) -> String {
    let mut hash = Sha256::new();
    hash.update([texture.format, texture.flags1]);
    hash.update((texture.bytes.len() as u64).to_le_bytes());
    hash.update(&*texture.bytes);
    if let Some(data) = &texture.float_struct {
        hash.update(data.unk00.to_le_bytes());
        for value in &data.values {
            hash.update(value.to_le_bytes());
        }
    }
    hex_digest(&hash.finalize())
}

fn merge(manifest: &mut Manifest, path: &str, package: &mut Tpf, old: Option<Tpf>) -> Result<()> {
    let generated = std::mem::take(&mut package.textures);
    if let Some(old) = old {
        if old.platform != Platform::Pc {
            return Err(AppError::conflict(format!("Cannot merge PC textures into {path}.")));
        }
        *package = old;
    }
    let mut previous = BTreeMap::new();
    for (i, entry) in package.textures.iter().enumerate() {
        previous.entry(entry.name.to_lowercase()).and_modify(|slot| *slot = None).or_insert(Some(i));
    }
    let mut written = BTreeSet::new();
    for mut texture in generated {
        let key = texture.name.to_lowercase();
        if !written.insert(key.clone()) || previous.get(&key) == Some(&None) {
            return Err(AppError::conflict(format!("Ambiguous texture {} in {path}.", texture.name)));
        }
        let old = previous.get(&key).copied().flatten().map(|i| &mut package.textures[i]);
        manifest.member(path, &texture.name, old.as_deref().map(digest), digest(&texture))?;
        if let Some(old) = old {
            texture.name.clone_from(&old.name);
            *old = texture;
        } else {
            package.textures.push(texture);
        }
    }
    Ok(())
}

impl Package {
    pub fn keep(&mut self, game: &Game, container: &str, manifest: &mut Manifest) -> Result<()> {
        for (low, package) in [(false, &mut self.full), (true, &mut self.low)] {
            let path = aet_path(container, low)?;
            let bytes = game.optional(&path)?;
            let old = bytes.as_deref().map(|bytes| game.decode::<Tpf>(bytes).map(|(tpf, _)| tpf)).transpose()?;
            merge(manifest, &path, package, old)?;
        }
        Ok(())
    }
    pub fn check(&self, full: &Tpf, low: &Tpf) -> Result<usize> {
        for (expected, saved) in [(&self.full, full), (&self.low, low)] {
            if expected.textures.len() != saved.textures.len()
                || expected.textures.iter().zip(&saved.textures).any(|(a, b)| {
                    a.name != b.name
                        || a.bytes != b.bytes
                        || a.format != b.format
                        || a.flags1 != b.flags1
                        || a.float_struct != b.float_struct
                })
            {
                return Err(AppError::invalid("A texture changed while merging the AET package."));
            }
        }
        let index = |p: &Tpf| p.textures.iter().map(|t| (t.name.to_lowercase(), t.clone())).collect::<BTreeMap<_, _>>();
        let (full, low) = (index(full), index(low));
        for made in &self.made {
            let name = &made.texture.name;
            let fail = |message: &str| AppError::invalid(format!("{name}: {message}"));
            let texture = full.get(&name.to_lowercase()).ok_or_else(|| fail("Missing texture in the ported TPF."))?;
            if texture.bytes != made.texture.bytes {
                return Err(fail("Texture changed while writing the TPF."));
            }
            let img = codec::decode(&texture.bytes)?;
            if let Some(mean) = made.mean {
                let sum = img.pixels().as_chunks::<4>().0.iter().map(|p| p[0] as f64 / 255.).sum::<f64>();
                if (sum / (img.width() * img.height()) as f64 - mean).abs() >= 0.02 {
                    return Err(fail("The BC4 mask changed its average value."));
                }
            }
            let twin =
                low.get(&format!("{}_l", name.to_lowercase())).ok_or_else(|| fail("Missing low-detail texture."))?;
            let start = Dds::from_bytes(&texture.bytes)?.data_offset();
            let second = Dds::from_bytes(&twin.bytes)?.data_offset();
            if !texture.bytes[start..].ends_with(&twin.bytes[second..]) {
                return Err(fail("Incorrect low-detail texture mip chain."));
            }
        }
        Ok(self.made.len() * 2)
    }
}

#[cfg(test)]
#[test]
fn repeat_texture_merge_checks_pixels_and_metadata_but_keeps_unrelated_entries() {
    use sb_io::SoulsFile;
    let texture = |name: &str, value| {
        let mut dds = Dds { dw_width: 4, dw_height: 4, dw_mip_map_count: 1, ..Default::default() };
        dds.ddspf.dw_flags = 4;
        dds.ddspf.dw_four_cc = "DXT1".into();
        Texture::from_dds(name, 0, 0, dds.write(&[value; 8]).unwrap().into(), Platform::Pc).unwrap()
    };
    let path = "/asset/aet/aet100/aet100_000.tpf.dcx";
    let generated = |value| Tpf { textures: vec![texture("AET100_000_a", value)], ..Default::default() };
    let mut manifest = Manifest::default();
    let mut first = generated(1);
    merge(&mut manifest, path, &mut first, None).unwrap();
    let mut saved = Tpf::from_bytes(&first.to_bytes().unwrap()).unwrap();
    saved.textures.push(texture("other", 5));
    saved.flag2 = 1;
    let mut legacy = Manifest::default();
    // A whole-file digest cannot distinguish prior port content from unrelated
    // user textures carried through an earlier merge.
    legacy.file_digests.insert(path.into(), hex_digest(&Sha256::digest(saved.to_bytes().unwrap())));
    let err = merge(&mut legacy, path, &mut generated(2), Some(saved.clone())).unwrap_err();
    assert_eq!(err.code, sb_contract::ErrorCode::Conflict);
    assert!(legacy.member_digests.is_empty());
    merge(&mut legacy, path, &mut generated(1), Some(saved.clone())).unwrap();
    assert_eq!(manifest.member_digests, legacy.member_digests);
    let mut next = generated(2);
    merge(&mut manifest, path, &mut next, Some(saved.clone())).unwrap();
    assert_eq!(manifest.member_digests.len(), 1);
    assert_eq!(next.flag2, 1);
    assert_eq!(next.textures[1].bytes, saved.textures[1].bytes);
    assert_eq!(next.textures[0].bytes, generated(2).textures[0].bytes);
    for edit in [0, 1, 2] {
        let mut changed = next.clone();
        match edit {
            0 => changed.textures[0].bytes = texture("user", 3).bytes,
            1 => changed.textures[0].format += 1,
            _ => changed.textures.push(texture("aet100_000_A", 2)),
        }
        let err = merge(&mut manifest, path, &mut generated(4), Some(changed)).unwrap_err();
        assert_eq!(err.code, sb_contract::ErrorCode::Conflict);
    }
}
