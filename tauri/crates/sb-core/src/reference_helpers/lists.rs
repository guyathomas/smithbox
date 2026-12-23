use std::collections::HashSet;

use sb_contract::Project;
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{AliasEntry, AliasType, Aliases, FileKind, ProjectModel};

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
        _ => None,
    }
}

pub(super) fn aliases(project: &Project) -> Option<&Aliases> {
    Some(&project.parts.get::<ProjectModel>().ok()?.aliases)
}

/// The alias of a value. A character is a number in the game's data and `c1000` in the list.
pub(super) fn find_alias<'a>(aliases: &'a Aliases, list: AliasType, value: &str) -> Option<&'a AliasEntry> {
    if list != AliasType::Characters {
        return aliases.find(list, value);
    }
    let id: u32 = value.parse().ok()?;
    aliases.find(list, &format!("c{id:04}"))
}

/// The number of a character: 1000 for `c1000`.
fn character_number(id: &str) -> Option<u32> {
    id.trim_start_matches(['c', 'C']).parse().ok()
}

/// The characters that the game and the project have files for, `c1000`, in order. Most, but not all, have an alias.
pub fn character_files(model: &ProjectModel) -> Vec<String> {
    let is_character = |name: &str| {
        let digits = name.strip_prefix(['c', 'C']);
        digits.is_some_and(|digits| digits.len() == 4 && digits.bytes().all(|b| b.is_ascii_digit()))
    };
    let mut seen = HashSet::new();
    let files = model.locator.list(FileKind::Characters).iter().map(|file| &file.name);
    let mut names: Vec<_> =
        files.filter(|name| is_character(name) && seen.insert(to_lower_invariant(name))).cloned().collect();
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
    let found = model.aliases.list(list).iter().filter(|entry| matches(&entry.id, &entry.name));
    found.map(|entry| choice(&entry.id, &entry.name, &entry.description)).collect()
}
