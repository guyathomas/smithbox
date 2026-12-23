//! Searches everything (`TextFinder.GetGlobalTextResult`). [`searched`] says in which containers, which have to be read, and
//! [`Search`] looks at their FMGs. Those are cheap to clone, so that no lock is held meanwhile.

use sb_contract::{DocId, Project, Result};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{is_unused, primary_language, Container, FmgDoc, TextAssets, TextBanks};

/// `SearchFilterType`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "TextSearchIn")]
pub enum SearchIn {
    PrimaryLanguage,
    AllLanguages,
}

/// `SearchMatchType`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "TextSearchMatch")]
pub enum SearchMatch {
    /// The ID or a part of the text.
    All,
    Id,
    Text,
}

/// The containers of the project to look in. A search goes through all; `for_replacement` leaves out those that aren't used
/// while the list hides them (`TextEditor_Container_List_Hide_Unused_Containers`), so that nothing changes unseen.
pub fn searched(project: &Project, wanted: SearchIn, for_replacement: bool) -> Result<Vec<&Container>> {
    let (banks, assets) = (project.parts.get::<TextBanks>()?, project.parts.get::<TextAssets>()?);
    let settings = &project.shared.get::<Settings>().text_editor;
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let language = primary_language(game, settings, assets);
    let without_unused = for_replacement && settings.TextEditor_Container_List_Hide_Unused_Containers;
    let is_wanted = |container: &&Container| {
        (wanted == SearchIn::AllLanguages || container.language == language)
            && !(without_unused && is_unused(game, &container.file.name))
    };
    Ok(banks.primary.containers().iter().filter(is_wanted).collect())
}

/// What to look for.
#[derive(Debug, Clone)]
pub struct Search {
    text: Option<String>,
    id: Option<i32>,
    ignore_case: bool,
}

/// An entry that was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "TextHit")]
pub struct Hit {
    pub fmg: DocId,
    pub entry: u32,
}

impl Search {
    pub fn new(term: &str, by: SearchMatch, ignore_case: bool) -> Self {
        let text = if ignore_case { to_lower_invariant(term) } else { term.to_owned() };
        Self {
            text: (by != SearchMatch::Id).then_some(text),
            id: searched_id(term).filter(|_| by != SearchMatch::Text),
            ignore_case,
        }
    }

    /// Each entry once. C# lists one twice that has the number as its ID and in its text.
    pub fn run<'a>(&self, fmgs: impl IntoIterator<Item = &'a FmgDoc>) -> Vec<Hit> {
        let mut hits = Vec::new();
        for fmg in fmgs {
            for (entry, uid) in fmg.entries().iter().zip(fmg.uids()) {
                if self.id == Some(entry.id) || entry.text.as_deref().is_some_and(|text| self.is_in(text)) {
                    hits.push(Hit { fmg: fmg.id, entry: *uid });
                }
            }
        }
        hits
    }

    fn is_in(&self, text: &str) -> bool {
        let Some(term) = &self.text else { return false };
        match self.ignore_case {
            true => to_lower_invariant(text).contains(term),
            false => text.contains(term),
        }
    }
}

/// The ID that a search term is, if it is one: digits only, so none below 0.
pub fn searched_id(term: &str) -> Option<i32> {
    term.bytes().all(|digit| digit.is_ascii_digit()).then(|| term.parse().ok()).flatten()
}
