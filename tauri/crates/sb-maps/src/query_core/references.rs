//! The references between the entries of a map file. They are names, which don't always find the same entry after
//! another one is deleted: one that only differs by case can take its place, and so can the next one with the same name.
//! Events can share a name, and a reference to one has a number: `path {2}` is the second `path`.

use std::collections::{BTreeSet, HashMap};

use sb_contract::{AppError, Result};
use sb_fields::{FieldDesc, FieldPath, Value};
use sb_io::encoding::to_lower_invariant;
use sb_msb::Msb;

use super::entry::Category;
use crate::read::{entries, MapFile};

/// More references to entries that aren't there than this aren't listed.
const MAX_LISTED: usize = 20;

/// Where an entry is: its list and its position in it.
pub(super) type Place = (Category, usize);

/// What a reference can mean: the entries of a list, or only those of one type.
type Scope<'a> = (Category, Option<&'a str>);

/// Prepares a map for the deletion of entries, so that every reference in the others still finds the entry that it does
/// now. Refuses the deletion if a reference to one of them would find another entry. If it would find none, writing the
/// map fails.
///
/// The C# doesn't look, and writes a reference to the other entry.
pub(super) fn keep_references(file: &mut MapFile, deleted: &BTreeSet<Place>) -> Result<()> {
    for Renumbered { list, index, path, name } in renumbered(file, deleted)? {
        let list = file.params_mut().into_iter().find(|(name, _)| *name == list);
        if let Some(entry) = list.and_then(|(_, param)| param.entry_mut(index)) {
            path.set(entry, Value::String(name))?;
        }
    }
    Ok(())
}

/// A reference that needs another number.
struct Renumbered {
    /// The list and the position of the entry that has it.
    list: &'static str,
    index: usize,
    path: FieldPath,
    name: String,
}

fn renumbered(file: &MapFile, deleted: &BTreeSet<Place>) -> Result<Vec<Renumbered>> {
    let names = Names::new(file, deleted);
    let (mut renumbered, mut lost) = (Vec::new(), Vec::new());
    if !names.can_be_mistaken() {
        return Ok(renumbered);
    }
    for (list, param) in file.params() {
        let category = Category::ALL.into_iter().find(|category| category.list() == list);
        for (index, entry) in entries(param).enumerate() {
            if category.is_some_and(|category| deleted.contains(&(category, index))) {
                continue;
            }
            sb_fields::walk(entry, &mut |path, field, value| {
                let name = value.as_str().filter(|name| !name.is_empty());
                let (Some(scope), Some(name)) = (scope(field), name) else { return };
                let Some(target) = names.find(scope, name, true) else { return };
                let found = names.find(scope, name, false);
                if found == Some(target) || (found.is_none() && target.is_deleted) {
                    return;
                }
                let name_now = names.reference_to(scope, target);
                if names.find(scope, &name_now, false) == Some(target) {
                    renumbered.push(Renumbered { list, index, path: path.clone(), name: name_now });
                } else {
                    let (kind, referrer) = (entry.kind().name, entry.name());
                    lost.push(format!("\"{kind} {referrer}\" references \"{name}\", which does not exist"));
                }
            });
        }
    }
    refuse(&lost).map(|()| renumbered)
}

/// What a field refers to, unless it is a model or nothing.
///
/// Only for events it matters which type is meant, as the other lists have no name twice.
fn scope(field: &FieldDesc) -> Option<Scope<'_>> {
    let ty = field.attribute("MSBReference")?.arg("ReferenceType")?;
    let mut classes = ty.split('+').skip(1);
    match classes.next() {
        Some("Part") => Some((Category::Part, None)),
        Some("Region") => Some((Category::Region, None)),
        Some("Event") => Some((Category::Event, classes.next())),
        None if ty.ends_with(".IMsbRegion") => Some((Category::Region, None)),
        _ => None,
    }
}

/// The entries that references can find, by their list and their name in lower case.
struct Names<'a>(HashMap<(Category, String), Vec<Named<'a>>>);

#[derive(Clone, Copy, PartialEq)]
struct Named<'a> {
    index: usize,
    name: &'a str,
    kind: &'static str,
    is_deleted: bool,
}

impl<'a> Names<'a> {
    fn new(file: &'a MapFile, deleted: &BTreeSet<Place>) -> Self {
        let mut names: HashMap<_, Vec<_>> = HashMap::new();
        for category in Category::ALL {
            for (index, entry) in entries(category.param(file)).enumerate() {
                let is_deleted = deleted.contains(&(category, index));
                let named = Named { index, name: entry.name(), kind: entry.kind().name, is_deleted };
                names.entry((category, to_lower_invariant(entry.name()))).or_default().push(named);
            }
        }
        Self(names)
    }

    /// Whether an entry that stays has the name of a deleted one, which is rare.
    fn can_be_mistaken(&self) -> bool {
        let mut groups = self.0.values();
        groups.any(|group| group.iter().any(|entry| entry.is_deleted) && group.iter().any(|entry| !entry.is_deleted))
    }

    /// The entry that a reference finds, as in `sb_msb`: the first with the name, or else the first whose name only
    /// differs by case, or else the one with the number. The deleted ones are only found `before` the deletion. (In DS2
    /// only the exact name counts. That is no difference here, as a map in which it matters can't be written.)
    fn find(&self, scope: Scope, name: &str, before: bool) -> Option<Named<'a>> {
        let like = self.like(scope, name, before);
        like.iter().find(|entry| entry.name == name).or(like.first()).copied().or_else(|| {
            let (name, number) = name.strip_suffix('}')?.rsplit_once(" {")?;
            let mut called = self.like(scope, name, before).into_iter().filter(|entry| entry.name == name);
            called.nth(number.parse::<usize>().ok()?.checked_sub(1)?)
        })
    }

    /// What finds an entry after the deletion.
    fn reference_to(&self, scope: Scope, target: Named) -> String {
        let name = target.name;
        let called = self.like(scope, name, false).into_iter().filter(|entry| entry.name == name);
        match called.take_while(|entry| *entry != target).count() {
            0 if !name.is_empty() => name.to_owned(),
            earlier => format!("{name} {{{}}}", earlier + 1),
        }
    }

    /// The entries with a name in any case.
    fn like(&self, (category, kind): Scope, name: &str, before: bool) -> Vec<Named<'a>> {
        let group = self.0.get(&(category, to_lower_invariant(name))).into_iter().flatten().copied();
        let is_meant = |entry: &Named| (before || !entry.is_deleted) && kind.is_none_or(|kind| entry.kind == kind);
        group.filter(is_meant).collect()
    }
}

/// The error of a map that couldn't be written, with everything that refers to entries that aren't there instead of only
/// the first.
pub(super) fn explain(file: &MapFile, error: AppError) -> AppError {
    let missing: Vec<_> = file.missing_references().unwrap_or_default().iter().map(ToString::to_string).collect();
    refuse(&missing).err().unwrap_or(error)
}

fn refuse(references: &[String]) -> Result<()> {
    let Some(first) = references.first() else { return Ok(()) };
    let mut details: Vec<_> = references.iter().take(MAX_LISTED).cloned().collect();
    if references.len() > MAX_LISTED {
        details.push(format!("and {} more", references.len() - MAX_LISTED));
    }
    Err(AppError::refused(first.clone()).with_details(details.join("\n")))
}
