//! The skeleton and clips of a model, from its anibnds.

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use sb_containers::ReadOptions;
use sb_contract::{ProjectType, Result};
use sb_havok::HavokCompendium;
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::animation_sets;
use sb_project::vfs::{FileSystem, VfsPath};

use super::anibnd::{
    base_name, file_name, is_animation_file, same_name, skeleton_id, stem, COMPENDIUM_ID, FIRST_ANIMATION,
};
use super::{AnimationReader, Clip, GameBinder, ReadError, SkeletonData};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelKind {
    /// Its animations are in binders beside its chrbnd.
    Character,
    /// An asset or object: its animations are in a binder inside its own.
    Asset,
}

/// The model to load animations for.
#[derive(Debug, Clone, Copy)]
pub struct AnimatedModel<'a> {
    pub kind: ModelKind,
    pub name: &'a str,
    /// The binder with the model, such as the chrbnd of a character or the geombnd of an asset.
    pub container: &'a VfsPath,
    /// Another model whose animations this one plays (`normalChangeAnimChrId` of an NpcParam). They are retargeted onto
    /// the model's own skeleton if its anibnd has one.
    pub animation_source: Option<&'a str>,
}

/// The skeleton and animations of a model.
///
/// The binders stay in memory, and a clip is decoded when it is first asked for: a character can have thousands, of
/// which few are played. Decoded clips are kept for as long as the package. Clips can be asked for from any thread, and
/// only a thread that asks for a clip that is being decoded waits.
#[derive(Debug)]
pub struct AnimationPackage {
    reader: AnimationReader,
    binders: Vec<Anibnd>,
    skeleton: Arc<SkeletonData>,
    animations: Vec<AnimationEntry>,
    source_model: String,
    retarget_skeleton: Option<Arc<SkeletonData>>,
}

/// An animation of a package.
#[derive(Debug)]
pub struct AnimationEntry {
    /// The name of its file without the extension, such as `a000_003000`.
    pub name: String,
    /// The ID of its file. In later games it is 1000000000 above that of the animation.
    pub id: i32,
    binder: usize,
    file: usize,
    clip: OnceLock<Option<Arc<Clip>>>,
}

#[derive(Debug)]
struct Anibnd {
    path: VfsPath,
    binder: GameBinder,
    compendium: Option<Arc<HavokCompendium>>,
}

/// What the binders of one model have. A set can lack a skeleton or animations.
#[derive(Default)]
struct AnimationSet {
    binders: Vec<Anibnd>,
    skeleton: Option<SkeletonData>,
    animations: Vec<AnimationEntry>,
}

/// The models whose animations a model plays, itself first. Variants of a character share those of a base character:
/// `c2041` plays those of `c2040`, or else those of `c2000`.
pub fn animation_set_names(kind: ModelKind, model: &str) -> Vec<String> {
    match kind {
        ModelKind::Character => animation_sets(model),
        ModelKind::Asset => vec![model.to_owned()],
    }
}

/// The anibnds of a character, which are beside its chrbnd. The base anibnd has the skeleton and comes first. Later
/// games have most clips in others, such as `c2010_div00` or `c0000_a00_hi`.
pub fn find_character_binders(files: &dyn FileSystem, container: &VfsPath, model: &str) -> Result<Vec<VfsPath>> {
    let folder = container.parent();
    let model = to_lower_invariant(model);
    let is_anibnd = |name: &str| {
        let name = to_lower_invariant(name);
        let suffix = name.strip_suffix(".dcx").unwrap_or(&name).strip_suffix(".anibnd");
        suffix.and_then(|name| name.strip_prefix(&model)).is_some_and(|rest| rest.is_empty() || rest.starts_with('_'))
    };
    let mut names: Vec<_> = files.list(&folder)?;
    names.retain(|file| !file.is_folder && is_anibnd(&file.name));

    // Demon's Souls has each binder twice, as X and X.dcx with the same content
    let keys: HashSet<_> = names.iter().map(|file| to_lower_invariant(&file.name)).collect();
    names.retain(|file| !keys.contains(&(to_lower_invariant(&file.name) + ".dcx")));

    names.sort_by_cached_key(|file| (stem(&file.name).encode_utf16().count(), to_upper(&file.name)));
    names.iter().map(|file| folder.join(&file.name)).collect()
}

/// What .NET compares by when it ignores case. Letters stay as they are if they become several, as ß does, or one of
/// the ASCII letters, as ı does.
fn to_upper(text: &str) -> String {
    let upper = |c: char| {
        let mut upper = c.to_uppercase();
        match (upper.next(), upper.next()) {
            (Some(upper), None) if c.is_ascii() || !upper.is_ascii() => upper,
            _ => c,
        }
    };
    text.chars().map(upper).collect()
}

impl AnimationEntry {
    /// Whether its clip was asked for, and can't be read.
    pub fn is_unreadable(&self) -> bool {
        matches!(self.clip.get(), Some(None))
    }
}

impl AnimationPackage {
    /// Reads the binders of a model, but none of its clips. `None` when the model has no animations or no skeleton for
    /// them.
    pub fn load(
        files: &dyn FileSystem,
        game: ProjectType,
        options: &ReadOptions,
        model: &AnimatedModel,
    ) -> Result<Option<Self>> {
        let loader = Loader { files, game, options, reader: AnimationReader::new(game, *options)?, model };
        let mut name = model.name;
        let mut own_skeleton = None;
        if let Some(source) = model.animation_source.filter(|source| !same_name(source, name)) {
            own_skeleton = loader.load_set(name)?.skeleton;
            name = source;
        }

        for source_model in animation_set_names(model.kind, name) {
            let set = loader.load_set(&source_model)?;
            match set.skeleton {
                Some(skeleton) if !set.animations.is_empty() => {
                    let mut animations = set.animations;
                    animations.sort_by_key(|animation| animation.id);
                    return Ok(Some(Self {
                        reader: loader.reader,
                        binders: set.binders,
                        skeleton: Arc::new(skeleton),
                        animations,
                        source_model,
                        retarget_skeleton: own_skeleton.map(Arc::new),
                    }));
                }
                // A character that shares a set usually has a skeleton of its own, in an anibnd without clips
                skeleton => own_skeleton = own_skeleton.or(skeleton),
            }
        }
        Ok(None)
    }

    /// The skeleton the clips are bound to.
    pub fn skeleton(&self) -> &Arc<SkeletonData> {
        &self.skeleton
    }

    /// The skeleton of the requested model, when it plays the animations of another and has one.
    pub fn retarget_skeleton(&self) -> Option<&Arc<SkeletonData>> {
        self.retarget_skeleton.as_ref()
    }

    /// The model whose animations these are, which can be another than the requested one.
    pub fn source_model(&self) -> &str {
        &self.source_model
    }

    /// In the order of their IDs.
    pub fn animations(&self) -> &[AnimationEntry] {
        &self.animations
    }

    /// The index of an animation by the ID that maps and events have for it.
    pub fn find_animation(&self, id: i32) -> Option<usize> {
        self.animations.iter().position(|animation| animation.id % FIRST_ANIMATION == id)
    }

    /// The clip of an animation, by its index in [`animations`](Self::animations). Decodes it the first time. `None` if
    /// it can't be read, which goes to the log once.
    pub fn clip(&self, animation: usize) -> Option<Arc<Clip>> {
        let entry = self.animations.get(animation)?;
        entry.clip.get_or_init(|| self.decode(animation, entry)).clone()
    }

    /// The Havok file of an animation.
    pub fn file(&self, animation: usize) -> Result<Cow<'_, [u8]>> {
        let entry = self.animations.get(animation);
        let entry = entry.ok_or_else(|| sb_io::Error::invalid_operation("There is no such animation."))?;
        let binder = &self.binders[entry.binder].binder;
        Ok(binder.read_file(&binder.files()[entry.file])?)
    }

    /// The type compendium that the file of an animation can refer to.
    pub fn compendium(&self, animation: usize) -> Option<&Arc<HavokCompendium>> {
        self.binders[self.animations.get(animation)?.binder].compendium.as_ref()
    }

    /// The anibnds with the files they are in, in the order they were searched. That of an asset is in the asset's own binder.
    pub fn binders(&self) -> impl Iterator<Item = (&VfsPath, &GameBinder)> {
        self.binders.iter().map(|anibnd| (&anibnd.path, &anibnd.binder))
    }

    fn decode(&self, animation: usize, entry: &AnimationEntry) -> Option<Arc<Clip>> {
        let name = &entry.name;
        let data = match self.file(animation) {
            Ok(data) => data,
            Err(error) => {
                tracing::error!(priority = "high", details = %error, "Failed to read animation {name}");
                return None;
            }
        };
        match self.reader.clip(&data, self.compendium(animation), &self.skeleton) {
            Ok(clip) => clip.map(Arc::new),
            Err(ReadError::UnsupportedVersion(message)) => {
                tracing::error!(priority = "low", "Animation {name} is in an unsupported Havok version: {message}");
                None
            }
            Err(ReadError::Failed(error)) => {
                tracing::error!(priority = "high", details = %error, "Failed to read animation {name}");
                None
            }
        }
    }
}

struct Loader<'a> {
    files: &'a dyn FileSystem,
    game: ProjectType,
    options: &'a ReadOptions,
    reader: AnimationReader,
    model: &'a AnimatedModel<'a>,
}

impl Loader<'_> {
    fn load_set(&self, name: &str) -> Result<AnimationSet> {
        let mut set = AnimationSet::default();
        let container = self.model.container;
        match self.model.kind {
            ModelKind::Character => {
                for path in find_character_binders(self.files, container, name)? {
                    if let Some(binder) = self.open(&path)? {
                        self.add_binder(&mut set, path, binder)?;
                    }
                }
                // Those of a shared set are bound to the bones of its own character, not to those of this chrbnd
                let is_own = same_name(stem(container.file_name()), name);
                if set.skeleton.is_none() && !set.animations.is_empty() && is_own {
                    set.skeleton = self.ragdoll_skeleton()?;
                }
            }
            ModelKind::Asset => {
                let Some(binder) = self.open(container)? else { return Ok(set) };
                if let Some(file) = binder.nested_anibnd(name) {
                    let anibnd = binder.read_file(file)?.into_owned();
                    let anibnd = GameBinder::open(self.game, anibnd, self.options)?;
                    self.add_binder(&mut set, container.clone(), anibnd)?;
                }
            }
        }
        Ok(set)
    }

    fn open(&self, path: &VfsPath) -> Result<Option<GameBinder>> {
        let Some(data) = self.files.try_read(path)? else { return Ok(None) };
        // Unpacked here because the binder would need a copy of the compressed data
        let data = sb_containers::unwrap_dcx(&data, self.options)?.0.into_owned();
        Ok(Some(GameBinder::open(self.game, data, self.options)?))
    }

    fn add_binder(&self, set: &mut AnimationSet, path: VfsPath, binder: GameBinder) -> Result<()> {
        let compendium = match binder.file(COMPENDIUM_ID) {
            Some(file) => Some(self.reader.compendium(&binder.read_file(file)?)?),
            None => None,
        };
        if set.skeleton.is_none() {
            if let Some(file) = binder.file(skeleton_id(binder.files().iter().map(|file| file.id))) {
                match self.reader.skeleton(&binder.read_file(file)?, compendium.as_ref()) {
                    Ok(skeleton) => set.skeleton = skeleton,
                    // The test characters of Demon's Souls, which then have no animations
                    Err(ReadError::UnsupportedVersion(message)) => {
                        tracing::error!(priority = "low", "Skeleton in an unsupported Havok version: {message}");
                    }
                    Err(ReadError::Failed(error)) => return Err(error.into()),
                }
            }
        }

        let index = set.binders.len();
        for (file, header) in binder.files().iter().enumerate() {
            let name = file_name(header);
            if is_animation_file(self.game, header.id, name) {
                set.animations.push(AnimationEntry {
                    name: stem(base_name(name)).to_owned(),
                    id: header.id,
                    binder: index,
                    file,
                    clip: OnceLock::new(),
                });
            }
        }
        set.binders.push(Anibnd { path, binder, compendium });
        Ok(())
    }

    /// The skeleton of a character whose anibnd has clips but no skeleton (c3290 in Dark Souls Remastered), from the
    /// ragdoll in its chrbnd.
    fn ragdoll_skeleton(&self) -> Result<Option<SkeletonData>> {
        let Some(container) = self.open(self.model.container)? else { return Ok(None) };
        for file in container.files() {
            let name = file_name(file);
            if !to_lower_invariant(name).ends_with(".hkx") {
                continue;
            }
            let read = || -> Result<_, ReadError> { self.reader.finest_skeleton(&container.read_file(file)?) };
            match read() {
                Ok(None) => {}
                Ok(skeleton) => return Ok(skeleton),
                Err(error) => {
                    tracing::error!(priority = "low", details = %error, "Failed to read the skeleton in {name}");
                }
            }
        }
        Ok(None)
    }
}
