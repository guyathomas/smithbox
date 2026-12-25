//! The animations that a character has: those that its time acts have an entry for, and the files in its animation binders
//! (`HavokAnimationIndex.cs`).
//!
//! A clip often names one that a character doesn't have, because most enemies share the graph `c9997.hkx`. So one that is
//! missing is only worth showing, and no error.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use sb_containers::{read_file_with, unwrap_dcx, BinderFileHeader, Bnd3, Bnd3Reader, Bnd4, Bnd4Reader, ReadOptions};
use sb_contract::{AppError, ErrorCode, InFile, Part, Project, ProjectType, Result, TaskContext};
use sb_io::encoding::to_lower_invariant;
use sb_io::SoulsFile;
use sb_project::project_model::names::pure_file_name;
use sb_project::project_model::{containers_game, read_options, FileEntry, FileKind, ProjectModel};
use sb_project::vfs::ProjectFiles;
use sb_scripts::tae::Tae;
use sb_settings::{Localization, Settings};

use super::file_index::{lock, same};
use crate::bank::file_name;

/// How many animations a category has. The full id of an animation is this times its category, and its id in there.
pub fn category_size(game: ProjectType) -> i64 {
    match game {
        ProjectType::DES | ProjectType::DS1 | ProjectType::DS1R => 10_000,
        _ => 1_000_000,
    }
}

/// The full id that a name stands for: 1012000 for `a001_012000`. `None` when it isn't the name of an animation. C# fails for
/// numbers that are too high.
pub fn parse_animation_name(name: &str, category_size: i64) -> Option<i64> {
    let (category, id) = split_name(name)?;
    category.parse::<i64>().ok()?.checked_mul(category_size)?.checked_add(id.parse().ok()?)
}

fn split_name(name: &str) -> Option<(&str, &str)> {
    let (category, id) = name.strip_prefix(['a', 'A'])?.split_once('_')?;
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|digit| digit.is_ascii_digit());
    (is_number(category) && is_number(id)).then_some((category, id))
}

/// The name as the game writes it: `a001_012000`, or `a01_2000` with small categories.
pub fn format_animation_name(category: i64, id: i64, category_size: i64) -> String {
    // The sign isn't one of the digits
    let number = |value: i64, digits: usize| {
        let sign = if value < 0 { "-" } else { "" };
        format!("{sign}{:0digits$}", value.unsigned_abs())
    };
    let (of_category, of_id) = if category_size == 10_000 { (2, 4) } else { (3, 6) };
    format!("a{}_{}", number(category, of_category), number(id, of_id))
}

/// The animations of the characters that were asked for. They are read from the saved files, so what is unsaved in the Time Act
/// Editor isn't in them.
#[derive(Debug, Default)]
pub struct Animations {
    /// By the name of the character in lower case.
    characters: HashMap<String, Arc<Slot>>,
}

impl Part for Animations {}

#[derive(Debug, Default)]
struct Slot {
    /// Locked while they are read.
    reading: Mutex<()>,
    read: OnceLock<Arc<CharacterAnimations>>,
}

impl Animations {
    /// Those of a character, such as `c0000`, which has the name of its binder with behaviors. `None` until they are
    /// [loaded](Self::load).
    pub fn get(project: &Project, character: &str) -> Option<Arc<CharacterAnimations>> {
        let characters = &project.parts.get::<Self>().ok()?.characters;
        characters.get(&to_lower_invariant(character))?.read.get().cloned()
    }

    /// Reads those of a character, unless that was done. When another task is reading them already, it waits for that one.
    pub fn load(cx: &TaskContext, character: &str) -> Result<Arc<CharacterAnimations>> {
        let slot = cx.edit(|project| {
            let characters = &mut project.parts.get_or_default::<Self>().characters;
            Ok(characters.entry(to_lower_invariant(character)).or_default().clone())
        })?;
        let _reading = lock(cx, &slot.reading)?;
        if let Some(read) = slot.read.get() {
            return Ok(read.clone());
        }
        let read = Arc::new(CharacterAnimations::read(cx, character)?);
        // Nobody sees it when they were forgotten in the meantime, and the next to ask reads them again
        Ok(slot.read.get_or_init(|| read).clone())
    }

    /// Lets the next [`load`](Self::load) read the files again.
    pub fn forget(project: &mut Project, character: &str) {
        if let Ok(animations) = project.parts.get_mut::<Self>() {
            animations.characters.remove(&to_lower_invariant(character));
        }
    }
}

/// The animations of a character.
#[derive(Debug, Default)]
pub struct CharacterAnimations {
    /// As it was asked for.
    pub character: String,
    /// What [`category_size`] is for the game.
    pub category_size: i64,
    /// Why some of the files couldn't be read. What was read before is there.
    pub error: Option<AppError>,
    /// The name of the time act that has an entry, by the full id of the animation.
    time_acts: HashMap<i64, Arc<str>>,
    /// The categories that have an entry, by the id in them.
    categories: HashMap<i64, BTreeSet<i64>>,
    /// In lower case, without extension.
    files: HashSet<String>,
}

impl CharacterAnimations {
    /// The time act that has an entry for an animation, by its full id.
    pub fn time_act(&self, full_id: i64) -> Option<&str> {
        self.time_acts.get(&full_id).map(|name| &**name)
    }

    /// Whether there is a file for an animation, by its name.
    pub fn has_file(&self, name: &str) -> bool {
        self.files.contains(&name.to_ascii_lowercase())
    }

    /// The categories whose time acts have an entry for an id, such as that of a `CustomManualSelectorGenerator`, in order.
    pub fn categories(&self, id: i64) -> impl ExactSizeIterator<Item = i64> + '_ {
        self.categories.get(&id).map(BTreeSet::iter).unwrap_or_default().copied()
    }

    /// The full ids of the animations with an entry in a time act.
    pub fn time_act_ids(&self) -> impl Iterator<Item = i64> + '_ {
        self.time_acts.keys().copied()
    }

    /// The number of animations with an entry in a time act.
    pub fn time_act_entries(&self) -> usize {
        self.time_acts.len()
    }

    pub fn files(&self) -> usize {
        self.files.len()
    }

    fn read(cx: &TaskContext, character: &str) -> Result<Self> {
        let reader = cx.read(|project| {
            let model = project.parts.get::<ProjectModel>()?;
            let game = model.descriptor.project_type;
            let options = read_options(containers_game(game)?, &project.shared.get::<Settings>());
            let binders = binders(model, character);
            Ok(Reader { cx, files: model.files.clone(), game, options, binders })
        })?;
        let mut animations =
            Self { character: character.to_owned(), category_size: category_size(reader.game), ..Self::default() };
        match reader.read(&mut animations) {
            Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
            Err(error) => {
                let words = cx.shared().get::<Localization>();
                let message = words.format("HAVOK_AnimationIndex_Load_Failed", &[&character]);
                tracing::error!("{message}: {error}");
                animations.error = Some(error);
            }
            Ok(()) => {}
        }
        Ok(animations)
    }

    fn add_time_act(&mut self, name: &str, binder_index: i32, tae: &Tae) {
        let name: Arc<str> = name.into();
        let size = self.category_size;
        for animation in &tae.animations {
            // The player has a time act for each category. An enemy has one, with the category in the ids
            let full_id = match animation.id >= size {
                true => animation.id,
                false => (i64::from(binder_index) * size).wrapping_add(animation.id),
            };
            self.time_acts.entry(full_id).or_insert_with(|| name.clone());
            self.categories.entry(full_id % size).or_default().insert(full_id / size);
        }
    }
}

/// The binders of a character: its own, and those split from it, such as `c0000_a00_hi` and `c4000_div01`.
fn binders(model: &ProjectModel, character: &str) -> Vec<FileEntry> {
    let split = to_lower_invariant(&format!("{character}_"));
    let is_its = |entry: &&FileEntry| {
        entry.path.key().starts_with("/chr")
            && (same(&entry.name, character) || to_lower_invariant(&entry.name).starts_with(&split))
    };
    model.locator.list(FileKind::TimeActs).iter().filter(is_its).cloned().collect()
}

struct Reader<'a> {
    cx: &'a TaskContext,
    files: ProjectFiles,
    game: ProjectType,
    options: ReadOptions,
    binders: Vec<FileEntry>,
}

impl Reader<'_> {
    fn read(&self, animations: &mut CharacterAnimations) -> Result<()> {
        let mut main = None;
        if let Some(entry) = self.binders.iter().find(|entry| same(&entry.name, &animations.character)) {
            if let Some(data) = self.files.fs().try_read(&entry.path)? {
                let binder = self.open(&data).in_file(entry.path.as_str())?;
                self.read_time_acts(&binder, animations).in_file(entry.path.as_str())?;
                main = Some((&entry.path, binder));
            }
        }
        for (done, entry) in self.binders.iter().enumerate() {
            self.cx.progress(done, self.binders.len())?;
            let binder = match main.take_if(|(path, _)| **path == entry.path) {
                Some((_, binder)) => Some(binder),
                None => match self.files.fs().try_read(&entry.path)? {
                    Some(data) => Binder::open(&data, &self.options).in_file(entry.path.as_str())?,
                    None => None,
                },
            };
            for file in binder.iter().flat_map(Binder::files) {
                let name = file_name(name_of(file)).split('.').next().unwrap_or_default();
                if split_name(name).is_some() {
                    animations.files.insert(name.to_ascii_lowercase());
                }
            }
        }
        Ok(())
    }

    fn open(&self, data: &[u8]) -> Result<Binder> {
        Binder::open(data, &self.options)?.ok_or_else(|| AppError::invalid("The file is no binder"))
    }

    /// As `TimeActContainerWrapper.ReadTimeActs`. A time act that can't be read is left out.
    fn read_time_acts(&self, outer: &Binder, animations: &mut CharacterAnimations) -> Result<()> {
        let is_inner = |file: &&BinderFileHeader| to_lower_invariant(name_of(file)).contains(".anibnd");
        let inner = outer.files().iter().find(is_inner);
        let inner = inner.map(|file| self.open(&outer.contents(file)?)).transpose()?;
        let binder = inner.as_ref().unwrap_or(outer);
        // Binders with this marker have their time acts at higher ids
        let is_marked = self.game != ProjectType::DES && binder.files().iter().any(|file| file.id == 9_999_999);
        let first = if is_marked { 5_000_000 } else { 3_000_000 };
        let is_time_act = |file: &&BinderFileHeader| to_lower_invariant(name_of(file)).contains(".tae");
        let mut files: Vec<_> = binder.files().iter().filter(is_time_act).collect();
        files.sort_by_key(|file| file.id);
        for file in files {
            self.cx.check()?;
            let data = binder.contents(file)?;
            // Categories without a time act have an empty file
            if data.len() < 4 {
                continue;
            }
            let name = pure_file_name(name_of(file));
            match read_file_with::<Tae>(&data, &self.options) {
                Ok((tae, _)) => animations.add_time_act(name, file.id % first, &tae),
                Err(error) => {
                    let words = self.cx.shared().get::<Localization>();
                    tracing::error!("{}: {error}", words.format("TAE_Data_Failed_To_Read_TimeAct", &[&name]));
                }
            }
        }
        Ok(())
    }
}

/// A binder whose files are only read when they are needed. The animations of the player are hundreds of megabytes.
enum Binder {
    Bnd3(Bnd3Reader),
    Bnd4(Bnd4Reader),
}

impl Binder {
    /// `None` when it is another file.
    fn open(data: &[u8], options: &ReadOptions) -> Result<Option<Self>> {
        let (plain, _) = unwrap_dcx(data, options)?;
        Ok(if Bnd4::is(&plain) {
            Some(Self::Bnd4(Bnd4Reader::new(plain.into_owned(), options)?))
        } else if Bnd3::is(&plain) {
            Some(Self::Bnd3(Bnd3Reader::new(plain.into_owned(), options)?))
        } else {
            None
        })
    }

    fn files(&self) -> &[BinderFileHeader] {
        match self {
            Self::Bnd3(binder) => &binder.files,
            Self::Bnd4(binder) => &binder.files,
        }
    }

    fn contents(&self, file: &BinderFileHeader) -> Result<Cow<'_, [u8]>> {
        Ok(match self {
            Self::Bnd3(binder) => binder.read_file(file)?,
            Self::Bnd4(binder) => binder.read_file(file)?,
        })
    }
}

fn name_of(file: &BinderFileHeader) -> &str {
    file.name.as_deref().unwrap_or_default()
}
