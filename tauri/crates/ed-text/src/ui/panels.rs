//! What the page shows beside its lists.

use sb_contract::{DocId, Project, Registry, Result};
use sb_settings::Settings;
use serde::Serialize;
use ts_rs::TS;

use super::listing::Listing;
use super::views::{TextSearch, TextSearched, TextViews};
use super::{words, OfView};
use crate::text_core::{
    container_info, fmg_info, group_of, is_compared, language_key, language_name, languages_of, reference_container,
    reference_of, FmgInfo, GroupMember, Reference, TextAssets, TextBanks, TextContainerInfo,
};
use sb_project::project_model::ProjectModel;

pub(super) fn register(r: &mut Registry) {
    r.query("text/views", |project, (): ()| {
        let views = project.parts.get::<TextViews>()?;
        Ok(OpenTextViews { views: views.open_views().map(|(view, _)| view).collect(), active: views.active() })
    });
    r.query("text/view", panel);
    r.query("text/view/reference", reference);
    r.query("text/languages", languages);
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct OpenTextViews {
    pub views: Vec<u32>,
    pub active: u32,
}

/// What a view shows. It changes with every `view-changed` of the view, with its `docs` and with the settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TextPanel {
    /// While it isn't read, `text/view/open-container` does that, unless it has a `problem`.
    pub container: Option<TextContainerInfo>,
    /// Whether the container is a file of its own instead of a binder.
    pub is_loose: bool,
    /// `DCX_KRAK`
    pub compression: String,
    pub file: Option<FmgInfo>,
    /// The entry that the contents are of.
    pub active: Option<u32>,
    /// How many of the entries in the list are selected.
    pub selected: usize,
    pub searches: TextSearches,
    /// The entries of the game that the project doesn't have any more, when the list shows those.
    pub deleted: Option<TextDeleted>,
    /// Whether the texts are compared with the game's.
    pub is_compared: bool,
    /// Null while the container isn't read, when any change can be the one that does it.
    pub docs: Option<Vec<DocId>>,
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextDeleted {
    pub count: usize,
    pub selected: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextSearches {
    pub containers: TextSearch,
    pub files: TextSearch,
    pub entries: TextSearch,
}

fn panel(project: &Project, args: OfView) -> Result<TextPanel> {
    let view = project.parts.get::<TextViews>()?.get(args.view)?;
    let (container, fmg) = (view.container(project)?, view.fmg(project)?);
    let file = container.zip(fmg).map(|(container, fmg)| fmg_info(project, container, fmg)).transpose()?;
    let listing = Listing::of(project, view)?;
    let deleted = listing.is_deleted().then(|| TextDeleted {
        count: listing.deleted().len(),
        selected: listing.deleted().iter().filter(|entry| view.is_selected(**entry)).count(),
    });
    let docs = match container {
        Some(container) if !container.is_read() => None,
        _ => Some(fmg.iter().map(|fmg| fmg.id).collect()),
    };
    Ok(TextPanel {
        container: container.map(|container| container_info(project, container)).transpose()?,
        is_loose: container.is_some_and(|container| container.is_loose()),
        compression: container.map(|container| format!("{:?}", container.compression())).unwrap_or_default(),
        file,
        active: view.active(project)?,
        selected: view.selected(project)?.len(),
        searches: TextSearches {
            containers: view.search(TextSearched::Containers),
            files: view.search(TextSearched::Files),
            entries: view.search(TextSearched::Entries),
        },
        deleted,
        is_compared: is_compared(project),
        docs,
        version: project.version(),
    })
}

/// The text beside each text that the contents show: the game's, or that of another language, as the user chose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextReference {
    pub version: u32,
    /// What it is from, in the user's language.
    pub source: String,
    /// The container that has to be read first, with `text/read`.
    pub unread: Option<u32>,
    pub texts: Vec<ReferenceText>,
}

/// Entries without one aren't there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ReferenceText {
    pub entry: u32,
    pub text: Option<String>,
}

fn reference(project: &Project, args: OfView) -> Result<TextReference> {
    let view = project.parts.get::<TextViews>()?.get(args.view)?;
    let (banks, assets) = (project.parts.get::<TextBanks>()?, project.parts.get::<TextAssets>()?);
    let (settings, words) = (project.shared.get::<Settings>(), words(project));
    let language = settings.text_editor.TextEditor_Contents_Reference_Category;
    let (from, source) = match settings.text_editor.TextEditor_Contents_Reference_Use_Vanilla {
        true => (Reference::Vanilla, "TEXT_Reference_Source_Vanilla"),
        false => (Reference::Language(language), language_key(language)),
    };
    let active = view.active(project)?;
    let group = active.and_then(|entry| group_of(banks, assets, entry)).unwrap_or_default();
    let mut entries: Vec<_> = group.iter().filter_map(GroupMember::entry).collect();
    if let Some(active) = active.filter(|active| !entries.contains(active)) {
        entries.push(active);
    }
    let text = |entry: u32| {
        reference_of(banks, entry, from).map(|found| ReferenceText { entry, text: found.text().map(str::to_owned) })
    };
    let container = view.container(project)?.and_then(|own| reference_container(banks, own, from));
    let unread = container.filter(|container| !container.is_read() && container.problem().is_none());
    Ok(TextReference {
        version: project.version(),
        source: words.get(source).to_owned(),
        unread: unread.map(|container| container.id),
        texts: entries.into_iter().filter_map(text).collect(),
    })
}

/// The languages that the game has, to choose from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextLanguageName {
    /// As `language` of a container.
    pub language: String,
    /// As the settings have it.
    pub category: i32,
    /// In the user's language.
    pub name: String,
}

fn languages(project: &Project, (): ()) -> Result<Vec<TextLanguageName>> {
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let words = words(project);
    let name = |language| TextLanguageName {
        language: language_name(language).to_owned(),
        category: language.0,
        name: words.get(language_key(language)).to_owned(),
    };
    Ok(languages_of(game).map(name).collect())
}
