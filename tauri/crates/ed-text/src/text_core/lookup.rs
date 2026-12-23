//! Finds the text for an ID by what the other editors call its FMG (`TextFinder.cs`), and the same entry elsewhere
//! (`TextReferenceLookup.cs`).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::services::TextLookup;
use sb_contract::{DocId, Project, ProjectType};
use sb_project::project_model::ProjectModel;
use sb_settings::{Settings, TextContainerCategory};

use super::{is_unused, primary_language_of, Container, FmgDoc, TextBanks};

/// An entry, with where it is, so that a link can go there.
#[derive(Debug, Clone, Copy)]
pub struct FoundText<'a> {
    pub container: &'a Container,
    pub fmg: &'a FmgDoc,
    pub index: usize,
}

impl<'a> FoundText<'a> {
    pub fn entry(&self) -> u32 {
        self.fmg.uids()[self.index]
    }

    pub fn id(&self) -> i32 {
        self.fmg.entries()[self.index].id
    }

    /// `None` when the entry is there but has no text.
    pub fn text(&self) -> Option<&'a str> {
        self.fmg.entries()[self.index].text.as_deref()
    }
}

/// The text of the project for an ID, in the primary language. `role` is what paramdefs, EMEDF and ESD metadata call the FMG:
/// a part of [`Naming::internal`](super::Naming::internal), so that `Title_Weapons` is also in the FMG of a DLC; in Dark
/// Souls II the name of the file. Without its sign, `offset` is added to `value`.
///
/// The containers that the game reads come before those that it has only for older versions, each in the order of the list.
/// Of several entries with the ID it is the first.
///
/// Fast enough to call for every row that is shown: the FMGs for a role are looked for once, and the entries of an FMG are
/// sorted once after a change, so what isn't there costs no more than what is.
pub fn find_text<'a>(project: &'a Project, role: &str, value: i32, offset: i32) -> Option<FoundText<'a>> {
    let banks = project.parts.get::<TextBanks>().ok()?;
    let id = value.checked_abs()?.wrapping_add(offset);
    banks.roles.of(project, banks, role).iter().find_map(|doc| {
        let fmg = banks.doc(*doc)?;
        Some(FoundText { container: banks.container_of(*doc)?, fmg, index: fmg.first_with_id(id)? })
    })
}

/// The FMGs that [`find_text`] looks in for a role, in this order. `TextBanks::container_of` gives the container of each.
pub fn fmgs_of_role<'a>(project: &'a Project, role: &str) -> Vec<&'a FmgDoc> {
    let Ok(banks) = project.parts.get::<TextBanks>() else { return Vec::new() };
    banks.roles.of(project, banks, role).iter().filter_map(|doc| banks.doc(*doc)).collect()
}

/// All that [`find_text`] can find for a role, by ID: the entries to choose from for a reference (`EmevdRolePicker.cs`).
/// It goes through all of them, so keep the answer until one of the [`fmgs_of_role`] changes or there are others.
pub fn texts_of_role<'a>(project: &'a Project, role: &str) -> Vec<FoundText<'a>> {
    let Ok(banks) = project.parts.get::<TextBanks>() else { return Vec::new() };
    let mut found = BTreeMap::new();
    for fmg in fmgs_of_role(project, role) {
        let Some(container) = banks.container_of(fmg.id) else { continue };
        for (index, entry) in fmg.entries().iter().enumerate() {
            found.entry(entry.id).or_insert(FoundText { container, fmg, index });
        }
    }
    found.into_values().collect()
}

/// More roles than all games have together: only somebody who makes them up gets there.
const MOST_ROLES: usize = 1000;

/// The FMGs to look in for each role. They change only when a container is read or closed, or with the primary language.
#[derive(Debug, Default)]
pub(super) struct Roles(Mutex<Known>);

#[derive(Debug, Default)]
struct Known {
    reads: u64,
    /// Those that `language` is from. They are another object after any change, and finding the language takes longer than a
    /// lookup.
    settings: Option<Arc<Settings>>,
    language: TextContainerCategory,
    docs: HashMap<String, Arc<[DocId]>>,
}

impl Roles {
    fn of(&self, project: &Project, banks: &TextBanks, role: &str) -> Arc<[DocId]> {
        let settings = project.shared.get::<Settings>();
        let mut known = self.0.lock();
        let is_current = known.settings.as_ref().is_some_and(|last| Arc::ptr_eq(last, &settings));
        if !is_current || known.reads != banks.reads || known.docs.len() > MOST_ROLES {
            let Ok(language) = primary_language_of(project) else { return Arc::default() };
            *known = Known { reads: banks.reads, settings: Some(settings), language, docs: HashMap::new() };
        }
        if let Some(docs) = known.docs.get(role) {
            return docs.clone();
        }
        let docs = docs_for(project, banks, known.language, role);
        known.docs.insert(role.to_owned(), docs.clone());
        docs
    }
}

fn docs_for(project: &Project, banks: &TextBanks, language: TextContainerCategory, role: &str) -> Arc<[DocId]> {
    let Ok(model) = project.parts.get::<ProjectModel>() else { return Arc::default() };
    let game = model.descriptor.project_type;
    let by_file = matches!(game, ProjectType::DS2 | ProjectType::DS2S);
    let of = |unused: bool| {
        let containers = banks.primary.of_language(language);
        let containers = containers.filter(move |container| is_unused(game, &container.file.name) == unused);
        containers.flat_map(move |container| {
            let is_it = move |fmg: &&FmgDoc| match by_file {
                true => *container.file.name == *role,
                false => fmg.internal_name().contains(role),
            };
            container.fmgs().iter().filter(is_it).map(|fmg| fmg.id)
        })
    };
    of(false).chain(of(true)).collect()
}

/// Where the text beside an entry comes from (the reference column of the Text Editor).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reference {
    Vanilla,
    Language(TextContainerCategory),
}

/// The entry with the same ID in the game's copy of the container, or in the project's one of another language. `None` also
/// when that container isn't read yet ([`reference_container`] says which one it is), or is the entry's own.
pub fn reference_of(banks: &TextBanks, entry: u32, from: Reference) -> Option<FoundText<'_>> {
    let (doc, index) = banks.find(entry)?;
    let own = banks.container_of(doc.id)?;
    let container = reference_container(banks, own, from).filter(|container| container.id != own.id)?;
    let fmg = container.fmg(doc.fmg_id)?;
    Some(FoundText { container, fmg, index: fmg.first_with_id(doc.entries()[index].id)? })
}

/// The container that [`reference_of`] looks in.
pub fn reference_container<'a>(banks: &'a TextBanks, of: &Container, from: Reference) -> Option<&'a Container> {
    match from {
        Reference::Vanilla => banks.vanilla.twin(of, of.language),
        Reference::Language(language) => banks.primary.twin(of, language),
    }
}

/// What the other editors call.
pub(super) struct Lookup;

impl TextLookup for Lookup {
    fn text(&self, project: &Project, role: &str, id: i32) -> Option<String> {
        find_text(project, role, id, 0)?.text().map(ToOwned::to_owned)
    }
}
