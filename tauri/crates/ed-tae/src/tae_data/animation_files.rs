//! The animation files of a source (`TimeActAnimationFiles.cs`).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use sb_containers::binder::BinderFileHeader;
use sb_contract::{InFile, Result};
use sb_havok::HavokFileInfo;
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::animation_sets;
use sb_project::vfs::{FileSystem, VfsPath};

use super::binders::{folder_of, BinderFormat, Reader};
use super::rules::{contains_ignoring_case, SourceRules};
use super::sources::{PendingAnimationFile, ReviewedClip, TimeActSource};

/// What a source's animation files are found with. It is taken from the source under a lock, and the search needs none.
#[derive(Debug, Clone)]
pub struct AnimationFilesOf {
    name: String,
    path: VfsPath,
    rules: SourceRules,
    pending: BTreeMap<i64, Arc<PendingAnimationFile>>,
}

/// The animation files in the binders of a source, by their full IDs. Only the headers of the binders are read, because a
/// character has thousands of files. Imported files that aren't saved yet come before the stored ones.
pub struct AnimationFiles {
    of: AnimationFilesOf,
    /// In the order they are searched: the first one with an animation is where it is at home.
    binders: Vec<(VfsPath, Reader)>,
    /// The binder of each file and its place in it.
    files: HashMap<i64, Vec<(usize, usize)>>,
    /// The character whose animations were found. It isn't the source when that one shares a set.
    pub set_name: String,
}

/// An animation file as it is in a binder.
pub struct StoredAnimation<'a> {
    pub header: &'a BinderFileHeader,
    pub binder: &'a VfsPath,
    reader: &'a Reader,
}

impl StoredAnimation<'_> {
    /// Still compressed.
    pub fn stored_bytes(&self) -> Result<&[u8]> {
        self.reader.stored(self.header)
    }

    pub fn bytes(&self) -> Result<Vec<u8>> {
        self.reader.read(self.header).map(Into::into)
    }
}

impl AnimationFilesOf {
    pub fn new(source: &TimeActSource) -> Self {
        Self {
            name: source.name.clone(),
            path: source.path.clone(),
            rules: source.rules,
            pending: source.pending().clone(),
        }
    }

    /// Those of a binder that isn't listed, such as one of another project. Nothing is imported there.
    pub fn at(name: String, path: VfsPath, rules: SourceRules) -> Self {
        Self { name, path, rules, pending: BTreeMap::new() }
    }

    /// A variant of a character can play the animations of another (c2041 those of c2040), which are only looked at with
    /// `with_shared_sets`.
    pub fn open(self, files: &dyn FileSystem, format: &BinderFormat, with_shared_sets: bool) -> Result<AnimationFiles> {
        let mut found =
            AnimationFiles { set_name: self.name.clone(), of: self, binders: Vec::new(), files: HashMap::new() };
        let of = &found.of;
        if of.rules.is_behavior() {
            // The IDs are those of actions. In the anibnds of the character they would find animations of others
            return Ok(found);
        }
        if !of.rules.is_character() {
            if let Some(container) = Reader::open(files, &of.path, format).in_file(of.path.as_str())? {
                if let Some(nested) = container.nested_anibnd(format)? {
                    let path = of.path.clone();
                    found.add(path, nested);
                }
            }
            return Ok(found);
        }
        let sets = if with_shared_sets { animation_sets(&of.name) } else { vec![of.name.clone()] };
        for set in sets {
            for path in character_binders(files, &found.of.path, &set)? {
                if let Some(binder) = Reader::open(files, &path, format).in_file(path.as_str())? {
                    found.add(path, binder);
                }
            }
            if !found.files.is_empty() {
                found.set_name = set;
                return Ok(found);
            }
            found.binders.clear();
        }
        Ok(found)
    }
}

/// The anibnds of a character beside another file: `c0000.anibnd`, then those split off from it, such as
/// `c0000_a00_hi.anibnd`.
pub fn character_binders(files: &dyn FileSystem, beside: &VfsPath, name: &str) -> Result<Vec<VfsPath>> {
    let folder = beside.parent();
    let name = to_lower_invariant(name);
    let is_of_character = |file: &str| {
        let file = to_lower_invariant(file);
        let file = file.strip_suffix(".dcx").unwrap_or(&file);
        let rest = file.strip_prefix(&name).and_then(|rest| rest.strip_suffix(".anibnd"));
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('_'))
    };
    let listed = files.list(&folder)?.into_iter().filter(|file| !file.is_folder && is_of_character(&file.name));
    let mut found = listed.map(|file| folder.join(&file.name)).collect::<Result<Vec<_>>>()?;
    // Demon's Souls has each one twice, also without compression
    let compressed: Vec<_> =
        found.iter().filter_map(|path| path.key().strip_suffix(".dcx")).map(str::to_owned).collect();
    found.retain(|path| !compressed.iter().any(|other| other == path.key()));
    // The base one first, which has the skeleton
    let length = |path: &VfsPath| path.file_name().split('.').next().map_or(0, |name| name.encode_utf16().count());
    found.sort_by_cached_key(|path| (length(path), path.as_str().to_ascii_uppercase()));
    found.dedup();
    Ok(found)
}

impl AnimationFiles {
    fn add(&mut self, path: VfsPath, reader: Reader) {
        let binder = self.binders.len();
        for (at, file) in reader.files().iter().enumerate() {
            if let Some(id) = self.of.rules.animation_of_file(file.id, file.name.as_deref().unwrap_or_default()) {
                self.files.entry(id).or_default().push((binder, at));
            }
        }
        self.binders.push((path, reader));
    }

    /// Whether any are stored.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Stored or imported.
    pub fn contains(&self, id: i64) -> bool {
        self.of.pending.contains_key(&id) || self.is_stored(id)
    }

    pub fn is_stored(&self, id: i64) -> bool {
        self.files.contains_key(&id)
    }

    /// Records the original member of each selected binder before queuing an import.
    pub fn pending_file(&self, id: i64, bytes: Vec<u8>, binders: Vec<VfsPath>) -> Result<Arc<PendingAnimationFile>> {
        let reviewed = self.review_clip(id, &binders)?;
        Ok(Arc::new(PendingAnimationFile { id, bytes, binders, reviewed }))
    }

    /// A split animation can have different contents in each binder. Read only the targeted clips.
    pub(crate) fn review_clip(&self, id: i64, binders: &[VfsPath]) -> Result<Arc<[ReviewedClip]>> {
        let locations = self.files.get(&id).into_iter().flatten();
        binders
            .iter()
            .map(|binder| {
                let stored = locations.clone().find(|&&(i, _)| self.binders[i].0 == *binder);
                let Some(&(i, at)) = stored else {
                    return Ok(ReviewedClip { binder: binder.clone(), name: None, bytes: None });
                };
                let reader = &self.binders[i].1;
                let header = &reader.files()[at];
                let bytes = reader.read(header)?.into_owned().into();
                Ok(ReviewedClip { binder: binder.clone(), name: header.name.clone(), bytes: Some(bytes) })
            })
            .collect()
    }

    /// The full IDs of the stored files, in no order.
    pub fn stored_ids(&self) -> impl Iterator<Item = i64> + '_ {
        self.files.keys().copied()
    }

    /// Without the imported ones, for other tools.
    pub fn stored(&self, id: i64) -> Option<StoredAnimation<'_>> {
        let (binder, at) = *self.files.get(&id)?.first()?;
        let (binder, reader) = self.binders.get(binder)?;
        Some(StoredAnimation { header: reader.files().get(at)?, binder, reader })
    }

    /// The name of the file, or the one it will get.
    pub fn file_name(&self, id: i64) -> String {
        match self.stored(id).and_then(|stored| stored.header.name.as_deref()) {
            Some(name) => name[folder_of(name).len()..].to_owned(),
            None => format!("{}.hkx", self.of.rules.animation_name(id)),
        }
    }

    /// The contents of a file, imported or stored. `None` when there is none.
    pub fn read(&self, id: i64) -> Result<Option<Vec<u8>>> {
        match self.of.pending.get(&id) {
            Some(file) => Ok(Some(file.bytes.clone())),
            None => self.stored(id).map(|stored| stored.bytes()).transpose(),
        }
    }

    /// The binder with this file name: `c3000_a00_hi.anibnd.dcx`.
    pub fn binder_named(&self, file_name: &str) -> Option<&VfsPath> {
        let name = to_lower_invariant(file_name);
        self.binders.iter().map(|(path, _)| path).find(|path| to_lower_invariant(path.file_name()) == name)
    }

    pub(crate) fn is_of_character(&self) -> bool {
        self.of.rules.is_character()
    }

    /// The binders that a file is in, or will be when it was imported.
    pub fn home_of(&self, id: i64) -> Vec<VfsPath> {
        match self.of.pending.get(&id) {
            Some(file) if !self.is_stored(id) => file.binders.clone(),
            _ => self.import_binders(id),
        }
    }

    /// The binders that an imported file goes into. One that is stored is replaced wherever it is, because split anibnds
    /// can have copies of it. A new one goes to the others of its category, or else where most animations are.
    pub fn import_binders(&self, id: i64) -> Vec<VfsPath> {
        if let Some(files) = self.files.get(&id) {
            let mut paths: Vec<VfsPath> = Vec::new();
            for (binder, _) in files {
                let path = &self.binders[*binder].0;
                if !paths.contains(path) {
                    paths.push(path.clone());
                }
            }
            return paths;
        }
        let size = self.of.rules.category_size();
        let mut counts = vec![0_usize; self.binders.len()];
        let mut has_category = vec![false; self.binders.len()];
        for (other, places) in &self.files {
            for binder in 0..self.binders.len() {
                if places.iter().any(|(place, _)| *place == binder) {
                    counts[binder] += 1;
                    has_category[binder] |= other / size == id / size;
                }
            }
        }
        let of_category = has_category.iter().position(|has| *has);
        // The first of those with the most
        let most = counts.iter().copied().max().filter(|count| *count > 0);
        let binder = of_category.or_else(|| counts.iter().position(|count| Some(*count) == most));
        vec![binder.map_or_else(|| self.of.path.clone(), |binder| self.binders[binder].0.clone())]
    }

    /// Whether a file has its types in a compendium that these binders don't have, such as one of another character. The
    /// game can't load it. A binder without any compendium isn't judged, because its files can use that of another
    /// character: Sekiro's c0010_c5000 has that of c5000.
    pub fn lacks_types(&self, hkx: &[u8], binders: &[VfsPath]) -> Result<bool> {
        let info = HavokFileInfo::read(&unpacked(hkx)?);
        if !info.uses_compendium || info.compendium_ref == 0 {
            return Ok(false);
        }
        for (_, reader) in self.binders.iter().filter(|(path, _)| binders.contains(path)) {
            let is_compendium = |file: &&BinderFileHeader| {
                contains_ignoring_case(file.name.as_deref().unwrap_or_default(), ".compendium")
            };
            let mut compendiums = reader.files().iter().filter(is_compendium).peekable();
            if compendiums.peek().is_none() {
                continue;
            }
            let mut has_types = false;
            for file in compendiums {
                let data = reader.read(file)?;
                has_types |= HavokFileInfo::read(&unpacked(&data)?).compendium_ids.contains(&info.compendium_ref);
            }
            if !has_types {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

fn unpacked(data: &[u8]) -> Result<std::borrow::Cow<'_, [u8]>> {
    Ok(if sb_containers::is_dcx(data) { sb_containers::decompress(data)?.0.into() } else { data.into() })
}
