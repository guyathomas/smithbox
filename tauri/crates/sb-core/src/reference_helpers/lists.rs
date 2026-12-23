use std::collections::HashSet;

use sb_contract::Project;
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{animation_sets, AliasEntry, AliasType, Aliases, FileKind, ProjectModel};

use super::{ChoicesOf, Link, PickChoice};
use crate::filter::{Candidate, Filter};

/// A project enum in the language of the user.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectEnum {
    pub name: String,
    pub options: Vec<EnumOption>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnumOption {
    /// The value, as the field writes it.
    pub key: String,
    pub name: String,
    pub description: String,
}

/// The project enums. The Param Editor has them, and others use them.
pub trait ProjectEnums: Send + Sync {
    /// By its key. `None` also when the project has no params.
    fn find(&self, project: &Project, key: &str) -> Option<ProjectEnum>;
}

pub(super) fn find_enum(project: &Project, key: &str) -> Option<ProjectEnum> {
    project.shared.service::<dyn ProjectEnums>()?.find(project, key)
}

/// The aliases that a link can have.
pub(super) fn alias_type(link: &Link) -> Option<AliasType> {
    match link {
        Link::Effect => Some(AliasType::Particles),
        Link::Sound { .. } => Some(AliasType::Sounds),
        Link::Alias { aliases } => Some(*aliases),
        Link::Animation { .. } => Some(AliasType::Animations),
        _ => None,
    }
}

pub(super) fn aliases(project: &Project) -> Option<&Aliases> {
    Some(&project.parts.get::<ProjectModel>().ok()?.aliases)
}

/// The alias of a value. A character is a number in the game's data and `c1000` in the list, as the C# Time Act Editor knows; its
/// Param Editor finds none below 1000, and calls 0 "None".
pub(super) fn find_alias<'a>(aliases: &'a Aliases, link: &Link, value: &str) -> Option<&'a AliasEntry> {
    if let Link::Animation { character, is_short } = link {
        let id: u32 = value.parse().ok()?;
        let name = match is_short {
            true => format!("a{:02}_{:04}", id / 10_000, id % 10_000),
            false => format!("a{:03}_{:06}", id / 1_000_000, id % 1_000_000),
        };
        let sets = character.as_deref().map(animation_sets).unwrap_or_default();
        let own = sets.iter().find_map(|set| aliases.find(AliasType::Animations, &format!("{set}_{name}")));
        return own.or_else(|| aliases.find(AliasType::Animations, &name));
    }
    let list = alias_type(link)?;
    if list != AliasType::Characters {
        return aliases.find(list, value);
    }
    let id: u32 = value.parse().ok()?;
    aliases.find(list, &format!("c{id:04}"))
}

/// The aliases of the animations that a character plays, with the number that the game's data has: its own, then those of
/// the characters it takes some from, then those for all.
fn animations<'a>(aliases: &'a Aliases, character: Option<&str>) -> Vec<(u64, &'a AliasEntry)> {
    // `c2041_a000_003000`, or `a000_003000`
    let number = |id: &str| {
        let (category, animation) = id.rsplit_once('_')?;
        let category = category.rsplit_once('_').map_or(category, |(_, category)| category).strip_prefix('a')?;
        let is_number = |text: &str| !text.is_empty() && text.bytes().all(|digit| digit.is_ascii_digit());
        if !is_number(category) || !is_number(animation) {
            return None;
        }
        let size = 10u64.checked_pow(animation.len() as u32)?;
        category.parse::<u64>().ok()?.checked_mul(size)?.checked_add(animation.parse().ok()?)
    };
    let list = aliases.list(AliasType::Animations);
    let sets = character.map(animation_sets).unwrap_or_default();
    let of_set = |set: &str| {
        let start = to_lower_invariant(&format!("{set}_"));
        list.iter().filter(move |entry| to_lower_invariant(&entry.id).starts_with(&start)).collect::<Vec<_>>()
    };
    let own = sets.iter().flat_map(|set| of_set(set));
    let all = own.chain(list.iter().filter(|entry| entry.id.starts_with('a')));
    let mut seen = HashSet::new();
    all.filter_map(|entry| Some((number(&entry.id)?, entry))).filter(|(number, _)| seen.insert(*number)).collect()
}

/// The number of a character: 1000 for `c1000`.
fn character_number(id: &str) -> Option<u32> {
    id.trim_start_matches(['c', 'C']).parse().ok()
}

fn character_names(model: &ProjectModel) -> impl Iterator<Item = &String> {
    let is_character = |name: &&String| {
        let digits = name.strip_prefix(['c', 'C']);
        digits.is_some_and(|digits| digits.len() == 4 && digits.bytes().all(|b| b.is_ascii_digit()))
    };
    model.locator.list(FileKind::Characters).iter().map(|file| &file.name).filter(is_character)
}

pub(super) fn has_character_files(project: &Project) -> bool {
    project.parts.get::<ProjectModel>().is_ok_and(|model| character_names(model).next().is_some())
}

/// The characters that the game and the project have files for, `c1000`, in order. Most, but not all, have an alias.
pub fn character_files(model: &ProjectModel) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut names: Vec<_> =
        character_names(model).filter(|name| seen.insert(to_lower_invariant(name))).cloned().collect();
    names.sort_by_cached_key(|name| to_lower_invariant(name));
    names
}

pub(super) fn choices(project: &Project, args: &ChoicesOf) -> Vec<PickChoice> {
    let filter = Filter::parse(&args.search, args.exact);
    let matches = |id: &str, name: &str| filter.matches(&Candidate::new(id).alias(name));
    let choice = |value: &str, name: &str, help: &str| PickChoice {
        value: value.to_owned(),
        label: format!("{value}: {name}"),
        help: help.to_owned(),
    };
    if let Link::Enum { name } = &args.link {
        let options = find_enum(project, name).unwrap_or_default().options;
        let found = options.iter().filter(|option| matches(&option.key, &option.name));
        return found.map(|option| choice(&option.key, &option.name, &option.description)).collect();
    }
    let (Some(list), Ok(model)) = (alias_type(&args.link), project.parts.get::<ProjectModel>()) else {
        return Vec::new();
    };
    if list == AliasType::Characters {
        // From the files, so that one without an alias can be picked too
        let files = character_files(model);
        let name = |id: &str| model.aliases.name(list, id).unwrap_or_default();
        let found = files.iter().filter(|id| matches(id, name(id)));
        return found.filter_map(|id| Some(choice(&character_number(id)?.to_string(), name(id), ""))).collect();
    }
    if let Link::Animation { character, .. } = &args.link {
        let all = animations(&model.aliases, character.as_deref()).into_iter();
        let all = all.map(|(number, entry)| (number.to_string(), entry));
        let found = all.filter(|(number, entry)| matches(number, &entry.name));
        return found.map(|(number, entry)| choice(&number, &entry.name, &entry.description)).collect();
    }
    let found = model.aliases.list(list).iter().filter(|entry| matches(&entry.id, &entry.name));
    found.map(|entry| choice(&entry.id, &entry.name, &entry.description)).collect()
}
