//! The lists of containers and of their files, with headings (`TextContainerList.cs`, `TextFileList.cs`). They are short, so
//! the page gets them whole.

use sb_contract::{DocId, Project, ProjectType, Registry, Result, VanillaStatus};
use sb_core::filter::Candidate;
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde::Serialize;
use ts_rs::TS;

use super::views::{TextSearched, TextView, TextViews};
use super::{words, OfView};
use crate::text_core::{
    container_info, fmg_info, is_unused, language_name, primary_language_of, Container, FmgDoc, FmgGroup, FmgInfo,
    GamePart, TextBanks, TextContainerInfo, TextFolder,
};

pub(super) fn register(r: &mut Registry) {
    r.query("text/view/containers", containers);
    r.query("text/view/files", files);
    r.query("text/view/status-version", |project, (): ()| {
        Ok(project.parts.get::<ProjectModel>()?.files.status_version())
    });
}

/// What the search and the settings leave of all containers. There are no `docs`, as for `text/containers`: ask again after any
/// change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TextContainerList {
    pub version: u32,
    /// The language that links lead to.
    pub primary_language: String,
    pub languages: Vec<TextLanguage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TextLanguage {
    /// `English`
    pub language: String,
    /// In the user's language.
    pub title: String,
    /// The one that is unfolded at first.
    pub is_primary: bool,
    /// One without a title, or in Dark Souls II one for each folder.
    pub folders: Vec<TextFolderRows>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextFolderRows {
    pub folder: Option<TextFolder>,
    pub title: Option<String>,
    pub rows: Vec<TextContainerRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextContainerRow {
    pub label: String,
    pub selected: bool,
    /// What the game does with it, when there are several.
    pub hint: Option<String>,
    pub info: TextContainerInfo,
}

const FOLDERS: [(TextFolder, &str); 3] = [
    (TextFolder::Common, "TEXT_ContainerList_DS2_Common"),
    (TextFolder::BloodMessage, "TEXT_ContainerList_DS2_Blood_Message"),
    (TextFolder::Talk, "TEXT_ContainerList_DS2_Talk"),
];

fn containers(project: &Project, args: OfView) -> Result<TextContainerList> {
    let view = project.parts.get::<TextViews>()?.get(args.view)?;
    let (settings, words) = (project.shared.get::<Settings>(), words(project));
    let settings = &settings.text_editor;
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let primary = primary_language_of(project)?;
    let filter = view.filter(TextSearched::Containers);

    let mut languages: Vec<TextLanguage> = Vec::new();
    for container in project.parts.get::<TextBanks>()?.primary.containers() {
        let is_primary = container.language == primary;
        let is_hidden =
            settings.TextEditor_Container_List_Hide_Unused_Containers && is_unused(game, &container.file.name);
        if is_hidden || (settings.TextEditor_Container_List_Display_Primary_Category_Only && !is_primary) {
            continue;
        }
        let info = container_info(project, container)?;
        let label = match settings.TextEditor_Container_List_Display_Community_Names {
            true => info.display_name.clone(),
            false => info.name.clone(),
        };
        let status = || info.vanilla;
        if !filter.matches(&Candidate::new(&label).status(&status)) {
            continue;
        }
        let hint = match settings.TextEditor_Container_List_Hide_Unused_Containers {
            true => None,
            false => hint(game, &container.file.name).map(|key| words.get(key).to_owned()),
        };
        // They come by language
        if languages.last().is_none_or(|last| last.language != info.language) {
            languages.push(TextLanguage {
                language: info.language.clone(),
                title: info.language_name.clone(),
                is_primary,
                folders: Vec::new(),
            });
        }
        let folders = &mut languages.last_mut().expect("one was just added").folders;
        let place = match folders.iter().position(|other| other.folder == container.folder) {
            Some(place) => place,
            None => {
                let title = FOLDERS.iter().find(|(folder, _)| Some(*folder) == container.folder);
                let title = title.map(|(_, key)| words.get(key).to_owned());
                folders.push(TextFolderRows { folder: container.folder, title, rows: Vec::new() });
                folders.len() - 1
            }
        };
        let selected = view.container_id() == Some(container.id);
        folders[place].rows.push(TextContainerRow { label, selected, hint, info });
    }
    let primary_language = language_name(primary).to_owned();
    Ok(TextContainerList { version: project.version(), primary_language, languages })
}

/// Which of several containers with the same texts the game reads.
fn hint(game: ProjectType, name: &str) -> Option<&'static str> {
    let has_several =
        matches!(game, ProjectType::DS3 | ProjectType::ER) && ["item", "menu"].iter().any(|part| name.contains(part));
    has_several.then(|| match name.contains("dlc2") || name.contains("dlc02") {
        true => "TEXT_ContainerList_Is_Primary_Container_TT",
        false => "TEXT_ContainerList_Obsolete_Container_TT",
    })
}

/// The files of the container that a view shows, as far as the search and the settings leave them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextFileList {
    pub version: u32,
    /// Null while the container isn't read, when any change can be the one that does it.
    pub docs: Option<Vec<DocId>>,
    pub sections: Vec<TextFileSection>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextFileSection {
    /// Null in Dark Souls II, where a container is one file.
    pub title: Option<String>,
    /// Which of the files for the base game and its DLCs the game looks in first.
    pub hint: Option<String>,
    pub rows: Vec<TextFileRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextFileRow {
    pub label: String,
    pub selected: bool,
    pub info: FmgInfo,
}

const GROUPS: [(FmgGroup, &str); 7] = [
    (FmgGroup::Common, "TEXT_FileList_ListHeader_General"),
    (FmgGroup::Menu, "TEXT_FileList_ListHeader_Menu"),
    (FmgGroup::Title, "TEXT_FileList_ListHeader_Title"),
    (FmgGroup::Summary, "TEXT_FileList_ListHeader_Summary"),
    (FmgGroup::Description, "TEXT_FileList_ListHeader_Description"),
    (FmgGroup::Effect, "TEXT_FileList_ListHeader_Effect"),
    (FmgGroup::Unknown, "TEXT_FileList_ListHeader_Unsorted"),
];

/// With the hints for the games where the order matters.
const PARTS: [(GamePart, &str, Option<&str>); 4] = [
    (GamePart::Base, "TEXT_FileList_ListHeader_Base", Some("TEXT_FileList_Base_Priority_TT")),
    (GamePart::Dlc1, "TEXT_FileList_ListHeader_DLC1", Some("TEXT_FileList_DLC1_Priority_TT")),
    (GamePart::Dlc2, "TEXT_FileList_ListHeader_DLC2", Some("TEXT_FileList_DLC2_Priority_TT")),
    // C# leaves out what it has no name for
    (GamePart::Unknown, "TEXT_FileList_ListHeader_Unsorted", None),
];

struct Section<'a> {
    title: Option<&'static str>,
    hint: Option<&'static str>,
    fmgs: Vec<&'a FmgDoc>,
}

/// The files in the order of the list.
fn sections<'a>(project: &'a Project, view: &TextView) -> Result<Vec<Section<'a>>> {
    let Some(container) = view.container(project)? else { return Ok(Vec::new()) };
    let banks = project.parts.get::<TextBanks>()?;
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let is_compared = crate::text_core::is_compared(project);
    let filter = view.filter(TextSearched::Files);
    let is_listed = |fmg: &&FmgDoc| {
        let status = || if is_compared { banks.fmg_status(fmg.id) } else { VanillaStatus::None };
        let (alias, id) = (fmg.naming.display().unwrap_or_default(), fmg.fmg_id.to_string());
        filter.matches(&Candidate::new(&fmg.name).alias(alias).secondary(&id).status(&status))
    };
    let fmgs: Vec<_> = container.fmgs().iter().filter(is_listed).collect();
    let of = |wanted: &dyn Fn(&FmgDoc) -> bool| fmgs.iter().copied().filter(|fmg| wanted(fmg)).collect::<Vec<_>>();
    let sections: Vec<_> = if container.folder.is_some() {
        vec![Section { title: None, hint: None, fmgs }]
    } else if project.shared.get::<Settings>().text_editor.TextEditor_Text_File_List_Grouped_Display {
        // The files that belong to a title are edited with it
        let is_shown =
            |fmg: &FmgDoc| !matches!(fmg.naming.group(), FmgGroup::Summary | FmgGroup::Description | FmgGroup::Effect);
        let with_hint = matches!(game, ProjectType::DS3 | ProjectType::ER);
        let section = |(part, title, hint): &(GamePart, &'static str, Option<&'static str>)| Section {
            title: Some(title),
            hint: hint.filter(|_| with_hint),
            fmgs: of(&|fmg| fmg.naming.part() == *part && is_shown(fmg)),
        };
        PARTS.iter().map(section).collect()
    } else {
        let section = |(group, title): &(FmgGroup, &'static str)| Section {
            title: Some(title),
            hint: None,
            fmgs: of(&|fmg| fmg.naming.group() == *group),
        };
        GROUPS.iter().map(section).collect()
    };
    Ok(sections.into_iter().filter(|section| !section.fmgs.is_empty()).collect())
}

pub(super) fn listed_fmgs(project: &Project, view: &TextView) -> Result<Vec<DocId>> {
    Ok(sections(project, view)?.iter().flat_map(|section| &section.fmgs).map(|fmg| fmg.id).collect())
}

fn files(project: &Project, args: OfView) -> Result<TextFileList> {
    let view = project.parts.get::<TextViews>()?.get(args.view)?;
    let container = view.container(project)?;
    let (settings, words) = (project.shared.get::<Settings>(), words(project));
    let settings = &settings.text_editor;
    let shown = view.fmg(project)?.map(|fmg| fmg.id);
    let row = |container: &Container, fmg: &FmgDoc| -> Result<TextFileRow> {
        let info = fmg_info(project, container, fmg)?;
        let mut label = match &info.display_name {
            Some(name) if settings.TextEditor_Text_File_List_Display_Community_Names => name.clone(),
            _ => info.name.clone(),
        };
        if settings.TextEditor_Text_File_List_Display_ID {
            label = format!("[{}] {label}", info.id);
        }
        let part = match info.part {
            GamePart::Dlc1 => " [DLC 1]",
            GamePart::Dlc2 => " [DLC 2]",
            GamePart::Base | GamePart::Unknown => "",
        };
        if !settings.TextEditor_Text_File_List_Grouped_Display {
            label.push_str(part);
        }
        Ok(TextFileRow { label, selected: shown == Some(fmg.id), info })
    };
    let mut all = Vec::new();
    for section in sections(project, view)? {
        let Some(container) = container else { break };
        all.push(TextFileSection {
            title: section.title.map(|key| words.get(key).to_owned()),
            hint: section.hint.map(|key| words.get(key).to_owned()),
            rows: section.fmgs.iter().map(|fmg| row(container, fmg)).collect::<Result<_>>()?,
        });
    }
    let docs = container.filter(|container| container.is_read());
    let docs = docs.map(|container| container.fmgs().iter().map(|fmg| fmg.id).collect());
    Ok(TextFileList { version: project.version(), docs, sections: all })
}
