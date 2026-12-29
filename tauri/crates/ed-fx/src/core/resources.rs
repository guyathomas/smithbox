//! The textures, models and animations in the binders, and how the game stores them. All of it is read from the game's own
//! files, so that nothing depends on which game it is.

use super::binders::{resource_key, SfxReader};
use super::entry::BinderRef;
use super::{text, FxBank, FxEntry};
use indexmap::IndexMap;
use sb_assets::tpf::{Dds, Tpf};
use sb_containers::{DcxType, ReadOptions};
use sb_contract::Result;
use sb_io::SoulsFile;
use sb_project::project_model::FileEntry;
use sb_project::vfs::{ProjectFiles, VfsPath};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// The members a save can replace in one binder, by folded file name including its extension.
/// Keep their full internal paths and fingerprints, never a second copy of the resources.
pub(super) type ResourceFiles = HashMap<String, StoredResource>;

#[derive(Clone)]
pub(super) struct StoredResource {
    pub name: Arc<str>,
    /// None when the member couldn't be read or its name isn't unique in this binder.
    pub digest: Option<[u8; 32]>,
}

impl StoredResource {
    pub fn new(name: Arc<str>, bytes: Option<&[u8]>) -> Self {
        Self { name, digest: bytes.map(|data| Sha256::digest(data).into()) }
    }

    pub fn can_replace(&self, name: &str, bytes: &[u8], recovering: bool) -> bool {
        // Recovery leaves the live binder alone. The original still has to have been a single readable member.
        &*self.name == name
            && self.digest.is_some_and(|old| recovering || <[u8; 32]>::from(Sha256::digest(bytes)) == old)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResourceKind {
    Texture,
    Model,
    Animation,
}

impl ResourceKind {
    pub const ALL: [Self; 3] = [Self::Texture, Self::Model, Self::Animation];

    /// As the schemas call it. Other names, such as `sound`, aren't resources of the binders.
    pub fn from_schema(name: &str) -> Option<Self> {
        Some(match name {
            "texture" => Self::Texture,
            "model" => Self::Model,
            "anibnd" => Self::Animation,
            _ => return None,
        })
    }

    /// Where the newer games have files of this kind, in `sfx`.
    pub(super) fn folder(self) -> &'static str {
        match self {
            Self::Texture => "tex",
            Self::Model => "model",
            Self::Animation => "hkx",
        }
    }
}

/// The resources of one kind by their names, such as `s88610_a`. Case doesn't count.
#[derive(Debug, Clone, Default)]
pub struct ResourceIndex {
    /// By name in upper case, in the order they were found.
    names: IndexMap<String, IndexedResource>,
}

#[derive(Debug, Clone)]
pub struct IndexedResource {
    pub name: Arc<str>,
    /// The binders with it, in the order of their paths.
    pub places: Vec<BinderRef>,
}

impl ResourceIndex {
    pub fn get(&self, name: &str) -> Option<&IndexedResource> {
        self.names.get(&text::fold(name))
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &IndexedResource> {
        self.names.values()
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// The first one with this number, whatever its digits and its ending: `s0003`, `s000002`, `s88610_a`.
    pub fn with_id(&self, id: i32) -> Option<&IndexedResource> {
        self.iter().find(|resource| {
            let digits = resource.name.split('_').next().unwrap_or_default();
            digits.get(1..).and_then(text::parse_int) == Some(id)
        })
    }

    fn places(&self) -> impl Iterator<Item = &BinderRef> {
        self.iter().flat_map(|resource| &resource.places)
    }

    pub(super) fn add(&mut self, name: &str, place: BinderRef) {
        self.places_mut(name).push(place);
    }

    /// The places of a resource, which is added if there is none.
    pub(super) fn places_mut(&mut self, name: &str) -> &mut Vec<BinderRef> {
        let new = || IndexedResource { name: name.into(), places: Vec::new() };
        &mut self.names.entry(text::fold(name)).or_insert_with(new).places
    }

    /// Removes places, and the resource if it has none left.
    pub(super) fn remove(&mut self, name: &str, removed: &[BinderRef]) {
        let key = text::fold(name);
        let Some(resource) = self.names.get_mut(&key) else { return };
        resource.places.retain(|place| !removed.contains(place));
        if resource.places.is_empty() {
            self.names.shift_remove(&key);
        }
    }
}

/// What has to be known of all binders to find where a resource goes. Made anew after each change.
#[derive(Debug)]
pub(super) struct Facts {
    /// By the name of the binder without extensions, in upper case.
    by_stem: HashMap<String, FileEntry>,
    /// The binder with the most resources of those without effects: `ds_sfxbnd_commonresources`.
    common: Option<FileEntry>,
    /// By key, those with a texture or model.
    with_resources: HashSet<String>,
    /// The name of an effect in each binder, by key.
    names: HashMap<String, Arc<str>>,
    /// That of the first effect.
    first_name: Option<Arc<str>>,
}

/// The name of a binder up to the first dot.
fn binder_stem(path: &VfsPath) -> &str {
    let name = path.file_name();
    match name.find('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

/// The names that the binder with the resources of an effect binder can have:
/// `frpg_sfxbnd_x_effect` and `_resource` in Dark Souls III, `ds_sfxbnd_commoneffects` and `commonresources` in Demon's
/// Souls, `sfx9999_Append` and `sfx9999res_Append` in Dark Souls II.
fn resource_siblings(stem: &str) -> Vec<String> {
    let mut names = vec![replace(stem, "_effect", "_resource"), replace(stem, "effects", "resources")];
    if let Some(rest) = stem.get(..3).filter(|start| start.eq_ignore_ascii_case("sfx")).map(|_| &stem[3..]) {
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        if end > 0 {
            names.push(format!("{}res{}", &stem[..3 + end], &rest[end..]));
        }
    }
    names.retain(|name| !text::is_same(name, stem));
    names
}

/// Replaces an ASCII text everywhere, in any case.
fn replace(text: &str, from: &str, to: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut result = String::with_capacity(text.len());
    let mut done = 0;
    for (at, _) in lower.match_indices(from) {
        result.push_str(&text[done..at]);
        result.push_str(to);
        done = at + from.len();
    }
    result + &text[done..]
}

/// The one that there are most of, the first one of several. This is the order of .NET's `GroupBy` and `OrderBy`.
fn commonest<T: Eq + std::hash::Hash>(items: impl Iterator<Item = T>) -> Option<T> {
    let mut counts: IndexMap<T, usize> = IndexMap::new();
    for item in items {
        *counts.entry(item).or_default() += 1;
    }
    let most = counts.values().copied().max()?;
    counts.into_iter().find(|(_, count)| *count == most).map(|(item, _)| item)
}

impl FxBank {
    pub fn resources(&self, kind: ResourceKind) -> &ResourceIndex {
        match kind {
            ResourceKind::Texture => &self.textures,
            ResourceKind::Model => &self.models,
            ResourceKind::Animation => &self.animations,
        }
    }

    pub(super) fn resources_mut(&mut self, kind: ResourceKind) -> &mut ResourceIndex {
        match kind {
            ResourceKind::Texture => &mut self.textures,
            ResourceKind::Model => &mut self.models,
            ResourceKind::Animation => &mut self.animations,
        }
    }

    fn facts(&self) -> &Facts {
        self.facts.get_or_init(|| {
            // Demon's Souls has binders twice. The compressed one is that which is read and written
            let (compressed, plain): (Vec<_>, Vec<_>) =
                self.binders.iter().partition(|binder| binder.path.has_extension(".dcx"));
            let mut by_stem = HashMap::new();
            for binder in compressed.into_iter().chain(plain) {
                by_stem.entry(text::fold(binder_stem(&binder.path))).or_insert_with(|| binder.clone());
            }
            let mut names = HashMap::new();
            for place in self.all().flat_map(FxEntry::binders) {
                names.entry(place.path().key().to_owned()).or_insert_with(|| place.name.clone());
            }
            let places = || self.textures.places().chain(self.models.places());
            let without_effects = places().filter(|place| !names.contains_key(place.path().key()));
            let common = commonest(without_effects.map(|place| place.path().key()));
            Facts {
                by_stem,
                common: common.and_then(|key| Some(places().find(|place| place.path().key() == key)?.binder.clone())),
                with_resources: places().map(|place| place.path().key().to_owned()).collect(),
                first_name: self.all().flat_map(FxEntry::binders).next().map(|place| place.name.clone()),
                names,
            }
        })
    }

    /// The name of an effect in this binder, else in any.
    pub(super) fn sample_name(&self, binder: &VfsPath) -> Option<&str> {
        let facts = self.facts();
        facts.names.get(binder.key()).or(facts.first_name.as_ref()).map(|name| &**name)
    }

    /// The binder that has the resources of the effects in a binder: its own for them, else itself if it has any, else the
    /// one that has the most and no effects, else itself.
    pub fn resource_binder(&self, effect_binder: &FileEntry) -> FileEntry {
        let facts = self.facts();
        let siblings = resource_siblings(binder_stem(&effect_binder.path));
        if let Some(sibling) = siblings.iter().find_map(|name| facts.by_stem.get(&text::fold(name))) {
            return sibling.clone();
        }
        if facts.with_resources.contains(effect_binder.path.key()) {
            return effect_binder.clone();
        }
        facts.common.as_ref().unwrap_or(effect_binder).clone()
    }

    /// The binders that a resource of an effect goes to: that of each of its binders, once.
    pub fn resource_binders(&self, entry: &FxEntry) -> Vec<FileEntry> {
        let mut binders: Vec<FileEntry> = Vec::new();
        for place in entry.binders() {
            let binder = self.resource_binder(&place.binder);
            if binders.iter().all(|known| known.path != binder.path) {
                binders.push(binder);
            }
        }
        binders
    }

    /// Whether the names of the game's textures end with their type, as `s88610_a` in Elden Ring, Armored Core VI and
    /// Nightreign. In the other games only a few do.
    pub fn has_typed_textures(&self) -> bool {
        let typed = self.textures.iter().filter(|texture| texture.name.contains('_')).count();
        typed * 2 > self.textures.len()
    }

    /// How many digits most names of a kind have: from 4 in Demon's Souls to 6 in Dark Souls II.
    pub fn resource_digits(&self, kind: ResourceKind) -> usize {
        let index = match kind {
            ResourceKind::Animation if self.animations.is_empty() => &self.models,
            _ => self.resources(kind),
        };
        let digits = index.iter().filter(|resource| resource_key(&resource.name).is_some());
        let count = |name: &str| name.chars().skip(1).take_while(char::is_ascii_digit).count();
        commonest(digits.map(|resource| count(&resource.name))).unwrap_or(5)
    }

    /// The name of a resource with this id, without extension: `s88610_a`, `s0003`. Without a type a texture gets `a` in
    /// the games whose textures have one.
    pub fn resource_stem(&self, kind: ResourceKind, id: i32, texture_type: Option<&str>) -> String {
        let number = id.to_string();
        let zeros = "0".repeat(self.resource_digits(kind).saturating_sub(number.len()));
        match kind {
            ResourceKind::Texture if self.has_typed_textures() => {
                let texture_type = texture_type.filter(|name| !name.is_empty()).unwrap_or("a");
                format!("s{zeros}{number}_{texture_type}")
            }
            _ => format!("s{zeros}{number}"),
        }
    }

    /// The extension of the files of a kind, with the dot: `.tpf`, `.anibnd`, and `.flver` or `.flv`.
    pub fn resource_extension(&self, kind: ResourceKind) -> String {
        match kind {
            ResourceKind::Texture => ".tpf".to_owned(),
            ResourceKind::Animation => ".anibnd".to_owned(),
            ResourceKind::Model => {
                let extensions = self.models.places().map(|place| text::extension(&place.name));
                commonest(extensions).unwrap_or_else(|| ".flver".to_owned())
            }
        }
    }

    /// The number after the highest that a texture, model or animation has, else the lowest free one with the digits of
    /// the game. They share their numbers: `s88610.flver` has `s88610_a.tpf`.
    pub fn free_resource_id(&self) -> i32 {
        let names = ResourceKind::ALL.into_iter().flat_map(|kind| self.resources(kind).iter());
        let used: HashSet<i32> = names.filter_map(|resource| Some(resource_key(&resource.name)?.id)).collect();
        let digits = self.resource_digits(ResourceKind::Texture).min(9) as u32;
        let highest = 10i32.pow(digits) - 1;
        let next = used.iter().max().map_or(1, |id| id.saturating_add(1));
        if next <= highest {
            return next;
        }
        (1..=highest).find(|id| !used.contains(id)).unwrap_or(next)
    }

    /// The files of the game of one kind: not those that wait to be saved.
    fn stored(&self, kind: ResourceKind) -> impl Iterator<Item = &BinderRef> {
        let is_waiting = |place: &BinderRef| self.pending.iter().any(|waiting| waiting.added.contains(place));
        self.resources(kind).places().filter(move |place| !is_waiting(place))
    }

    /// The name of a file of a kind, if possible in this binder.
    pub(super) fn template_name(&self, kind: ResourceKind, binder: &VfsPath) -> Option<Arc<str>> {
        let here = self.stored(kind).find(|place| place.path() == binder);
        here.or_else(|| self.stored(kind).next()).map(|place| place.name.clone())
    }

    /// Where to read a sample of a kind for a binder. None if the game has none of the kind.
    pub fn sample_source(&self, kind: ResourceKind, binder: &FileEntry) -> Option<SampleSource> {
        let places: Vec<_> = self.stored(kind).collect();
        let path = match places.iter().any(|place| place.path() == &binder.path) {
            true => &binder.path,
            false => places.first()?.path(),
        };
        let names = places.iter().filter(|place| place.path() == path).map(|place| text::fold(&place.name));
        Some(SampleSource {
            kind,
            binder: binder.path.key().to_owned(),
            path: path.clone(),
            names: names.collect(),
            known: self.samples.get(&(kind, binder.path.key().to_owned())).cloned(),
        })
    }

    /// Keeps a sample for the next one who asks, until a save.
    pub(super) fn keep_sample(&mut self, source: &SampleSource, sample: &Option<Arc<ResourceSample>>) {
        self.samples.insert((source.kind, source.binder.clone()), sample.clone());
    }
}

/// By the kind and the key of the binder. None if it couldn't be read.
pub(super) type Samples = HashMap<(ResourceKind, String), Option<Arc<ResourceSample>>>;

/// A file of the game that new ones are made like.
#[derive(Debug, Clone)]
pub struct ResourceSample {
    /// Without compression.
    pub bytes: Vec<u8>,
    pub compression: DcxType,
    /// In its binder.
    pub file_id: i32,
    /// Only for textures.
    pub tpf: Option<Tpf>,
    /// The DXGI formats of the first 40 textures in the binder, each with the format byte that its TPF has for it.
    pub formats: IndexMap<u32, u8>,
}

impl ResourceSample {
    /// Whether the game numbers the files of this kind from 100000, 200000 or 300000.
    pub fn is_banded(&self) -> bool {
        self.file_id >= super::binders::KIND_BAND
    }
}

/// What is needed to read a [`ResourceSample`] without a lock of the project.
#[derive(Debug, Clone)]
pub struct SampleSource {
    kind: ResourceKind,
    /// The one it was asked for, and the one it is in.
    binder: String,
    path: VfsPath,
    /// In upper case.
    names: HashSet<String>,
    known: Option<Option<Arc<ResourceSample>>>,
}

impl SampleSource {
    /// Reads the whole binder, which can take seconds, unless a sample was kept.
    pub fn read(&self, files: &ProjectFiles, options: &ReadOptions) -> Result<Option<Arc<ResourceSample>>> {
        if let Some(known) = &self.known {
            return Ok(known.clone());
        }
        let data = files.fs().read(&self.path)?;
        // As C#, which looks for a BND3 in every game here
        let reader = SfxReader::open(data.to_vec(), true, options)?;
        drop(data);
        let mut sample: Option<ResourceSample> = None;
        let wanted = reader
            .files()
            .iter()
            .filter(|file| file.name.as_deref().is_some_and(|name| self.names.contains(&text::fold(name))));
        let most = if self.kind == ResourceKind::Texture { 40 } else { 1 };
        for file in wanted.take(most) {
            let stored = reader.read(file)?;
            let (bytes, compression) = sb_containers::unwrap_dcx(&stored, options)?;
            let sample = sample.get_or_insert_with(|| ResourceSample {
                bytes: bytes.to_vec(),
                compression,
                file_id: file.id,
                tpf: None,
                formats: IndexMap::new(),
            });
            if self.kind == ResourceKind::Texture {
                sample.add_formats(&bytes, options);
            }
        }
        if let Some(sample) =
            sample.as_mut().filter(|sample| self.kind == ResourceKind::Texture && sample.tpf.is_none())
        {
            sample.tpf = Tpf::from_bytes_with(&sample.bytes, options.ignore_asserts).ok();
        }
        Ok(sample.map(Arc::new))
    }

    pub(super) fn path(&self) -> &VfsPath {
        &self.path
    }
}

impl ResourceSample {
    /// A file or texture that can't be read is left out.
    fn add_formats(&mut self, bytes: &[u8], options: &ReadOptions) {
        let Ok(tpf) = Tpf::from_bytes_with(bytes, options.ignore_asserts) else { return };
        for texture in &tpf.textures {
            let dds = texture.headerize().and_then(|dds| Dds::from_bytes(&dds));
            if let Ok(dds) = dds {
                self.formats.entry(dds.dxgi_format().0).or_insert(texture.format);
            }
        }
        if self.tpf.is_none() && tpf.textures.len() == 1 {
            self.tpf = Some(tpf);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binders_with_the_resources_of_others() {
        let siblings = |name| resource_siblings(name);
        assert_eq!(siblings("frpg_sfxbnd_c1200_Effect"), ["frpg_sfxbnd_c1200_resource"]);
        assert_eq!(siblings("ds_sfxbnd_commoneffects"), ["ds_sfxbnd_commonresources"]);
        assert_eq!(siblings("sfx5037"), ["sfx5037res"]);
        assert_eq!(siblings("SFX9999_Append"), ["SFX9999res_Append"]);
        assert_eq!(siblings("sfxbnd_m13"), [""; 0]);
        assert_eq!(siblings("a_effects"), ["a_resources", "a_resources"]);
        assert_eq!(siblings("sf"), [""; 0]);
    }

    #[test]
    fn the_commonest_is_the_first_of_equals() {
        assert_eq!(commonest([3, 1, 1, 2, 2].into_iter()), Some(1));
        assert_eq!(commonest(std::iter::empty::<i32>()), None);
    }
}
