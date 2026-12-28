use std::sync::LazyLock;

use fancy_regex::{escape, Captures, NoExpand, Regex};
use sb_contract::{ProjectType, Result};
use sb_havok::Value;

use super::edit::Operation;
use crate::behavior_core::{same, text, Behavior, Copier};
use crate::doc_model::{gone, Place};

/// A name of an animation: `a000_003000` of the category 0 with the id 3000.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimationName {
    pub category: i64,
    pub category_digits: usize,
    pub id_digits: usize,
}

impl AnimationName {
    pub fn parse(name: &str) -> Option<Self> {
        let (category, id) = name.strip_prefix(['a', 'A'])?.split_once('_')?;
        let is_number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
        let category = (is_number(category) && is_number(id)).then_some(category)?;
        Some(Self { category: category.parse().ok()?, category_digits: category.len(), id_digits: id.len() })
    }

    /// How the game writes them.
    pub fn of(game: ProjectType, category: i64) -> Self {
        let (category_digits, id_digits) = if has_short_ids(game) { (2, 4) } else { (3, 6) };
        Self { category, category_digits, id_digits }
    }

    /// The last category that the game has names for.
    pub fn last_category(game: ProjectType) -> i64 {
        10_i64.pow(Self::of(game, 0).category_digits as u32) - 1
    }

    pub fn with_id(&self, id: i64) -> String {
        format!("{}_{}", self.folder(), digits(id, self.id_digits))
    }

    /// `a000`, the folder of the animations of the category.
    pub fn folder(&self) -> String {
        format!("a{}", digits(self.category, self.category_digits))
    }
}

/// The older games have ids of four digits.
fn has_short_ids(game: ProjectType) -> bool {
    matches!(game, ProjectType::DES | ProjectType::DS1 | ProjectType::DS1R)
}

/// As the format `D3` of .NET: a minus comes before the zeroes.
fn digits(value: i64, count: usize) -> String {
    format!("{}{:0count$}", if value < 0 { "-" } else { "" }, value.unsigned_abs())
}

impl Behavior<'_> {
    /// The category of a clip's animation: 20 of `a020_003000`. `None` when its name isn't of that kind.
    pub fn clip_category(&self, clip: &Place) -> Option<i64> {
        AnimationName::parse(self.text(clip, "animationName")).map(|name| name.category)
    }

    /// The clips of a `CustomManualSelectorGenerator`.
    pub fn clips_of(&self, selector: &Place) -> impl Iterator<Item = Place> + '_ {
        let generators = selector.targets_in(self.document, "generators").into_iter().flatten();
        generators.filter(|generator| self.class_name(generator) == "hkbClipGenerator")
    }

    /// The category behind the last one of a selector, whose clips are in the order of their categories in the game's files.
    pub fn free_category(&self, selector: &Place) -> i64 {
        self.clips_of(selector).filter_map(|clip| self.clip_category(&clip)).max().map_or(0, |last| last + 1)
    }

    /// The selectors that have a clip.
    pub fn clip_selectors(&self, clip: &Place) -> impl Iterator<Item = &Place> {
        self.symbols.parents(clip).filter(|parent| self.class_name(parent) == "CustomManualSelectorGenerator")
    }

    /// How many selectors have an animation id.
    pub fn count_selectors(&self, animation: i64) -> usize {
        self.symbols.selectors.iter().filter(|selector| i64::from(self.int(selector, "animId")) == animation).count()
    }
}

impl Operation<'_> {
    /// Adds a clip for a category to a `CustomManualSelectorGenerator`: `aCCC_` with the animation id of the selector. It is a copy
    /// of the clip that is given, or else of one of the selector's or the file's, and is put at the end.
    pub fn add_animation(&mut self, selector: &Place, category: i64, template: Option<&Place>) -> Result<Place> {
        let behavior = self.behavior;
        let Some(generators) = self.list(selector, "generators") else {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_No_Generators", &[]));
        };
        let animation = i64::from(behavior.int(selector, "animId"));
        let animation = AnimationName::of(self.context.game, category).with_id(animation);
        let clips: Vec<_> = behavior.clips_of(selector).collect();
        if clips.iter().any(|clip| same(behavior.text(clip, "animationName"), &animation)) {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_Clip_Exists", &[&animation]));
        }
        let Some(template) = template.or(clips.first()).or(behavior.symbols.clips.first()) else {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_No_Template_Clip", &[]));
        };
        let mut copier = Copier::new(behavior, true);
        let clip = copier.copy(&mut self.draft, template)?;
        let new = copier.copy_of(template).ok_or_else(gone)?;
        self.play(&new, &animation, category)?;
        self.draft.push(&generators, clip)?;
        Ok(new)
    }

    /// Makes the copy of a clip play another animation: the name of that, its own name, and the number that the animation has in
    /// the file (`RetargetClip`).
    pub(super) fn play(&mut self, copy: &Place, animation: &str, category: i64) -> Result<()> {
        self.rename_clip(copy, animation)?;
        let behavior = self.behavior;
        let plays_it = |clip: &&Place| same(behavior.text(clip, "animationName"), animation);
        let known = behavior.symbols.clips.iter().find(plays_it);
        if self.record(copy).and_then(|clip| clip.get("animationInternalId")).is_none() {
            // Dark Souls 3
            return if known.is_some() { Ok(()) } else { self.list_in_character_file(animation) };
        }
        let number = match known {
            Some(clip) => i64::from(behavior.int(clip, "animationInternalId")),
            None => self.animation_number(animation, category)?,
        };
        self.draft.set_field(copy, "animationInternalId", number)
    }

    /// Gives the copy of a clip the name of another animation, and changes its own name with it.
    pub(super) fn rename_clip(&mut self, copy: &Place, animation: &str) -> Result<()> {
        let clip = self.record(copy).ok_or_else(gone)?;
        let name = replace_name(text(clip, "name"), text(clip, "animationName"), animation);
        let new = Value::from(animation);
        // Named like before, which mostly has the name of its animation in its own. If not, the two names are one text, which is
        // once in the file.
        self.draft.set_field(copy, "name", name.map_or_else(|| new.clone(), Value::from))?;
        self.draft.set_field(copy, "animationName", new)
    }

    /// The number of an animation that no clip played before the edit. It is added to the names of the animations, unless this edit
    /// has done that already. C# only looks at the names for a new clip, and adds the same name again for a copied one.
    pub(super) fn animation_number(&mut self, animation: &str, category: i64) -> Result<i64> {
        let Some(list) = self.list(&self.behavior.symbols.string_data, "animationNames") else {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_No_Animation_Names", &[]));
        };
        let (names, added) = (self.behavior.names(crate::doc_model::IndexRole::Animation), &self.new_animations);
        let names: Vec<&str> = names.iter().flat_map(|names| names.iter()).collect();
        let Some(last) = names.last() else {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_No_Animation_Names", &[]));
        };
        let known =
            names.iter().copied().chain(added.iter().map(String::as_str)).position(|path| same(stem(path), animation));
        if let Some(number) = known {
            return Ok(number as i64);
        }
        let folder = AnimationName::of(self.context.game, category).folder();
        let path = animation_path(last, animation, &folder);
        self.new_animations.push(path.clone());
        self.draft.push(&list, path).map(|number| number as i64)
    }
}

/// A name with a part of it replaced, whatever its case. `None` when the part isn't in it.
fn replace_name(name: &str, part: &str, with: &str) -> Option<String> {
    let part = Regex::new(&format!("(?i){}", escape(part))).ok().filter(|_| !part.is_empty())?;
    part.is_match(name).ok()?.then(|| part.replace_all(name, NoExpand(with)).into_owned())
}

/// `a000_003000` of `..\..\Model\chr\c0000\hkx\a000\a000_003000.hkx`.
fn stem(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// The path of a new animation, made of that of another one (`MakeAnimationPath`).
fn animation_path(template: &str, animation: &str, folder: &str) -> String {
    static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i)a[0-9]+_[0-9]+").expect("a pattern"));
    static FOLDER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)([\\/])a[0-9]+([\\/])").expect("a pattern"));
    let path = NAME.replace_all(template, NoExpand(animation));
    FOLDER.replace_all(&path, |found: &Captures<str>| format!("{}{folder}{}", &found[1], &found[2])).into_owned()
}
