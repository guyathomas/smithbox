use sb_contract::{
    Availability, Descriptor, DocId, Editor, HistoryId, Project, Result, SaveReport, SaveScope, TaskContext,
    UnsavedFile,
};
use sb_edit::{wait_for_saves, Edit};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{self, ProjectModel};
use sb_settings::Localization;

use crate::behavior_core::Bookmarks;
use crate::editor_ui::{self, HavokViews};
use crate::scripts::{Script, Scripts};

use super::{saving, HavokBank, ObjectNames, BEHAVIOR, HAVOK};

/// The two editors of Havok files, as the host knows them. They differ in the categories they have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HavokEditor {
    Havok,
    Behavior,
}

impl HavokEditor {
    /// Those with a text, which only the Behavior Editor has.
    fn scripts(self, project: &Project) -> impl Iterator<Item = &Script> {
        let scripts = project.parts.get::<Scripts>().ok().filter(|_| self == Self::Behavior);
        scripts.into_iter().flat_map(Scripts::iter).filter(|script| script.error.is_none())
    }
}

impl Editor for HavokEditor {
    fn id(&self) -> &'static str {
        match self {
            Self::Havok => HAVOK,
            Self::Behavior => BEHAVIOR,
        }
    }

    fn available(&self, descriptor: &Descriptor) -> Availability {
        project_model::available(self.id(), descriptor)
    }

    /// No binder is read before a view opens it.
    fn load(&self, cx: &TaskContext) -> Result<()> {
        let (model, text) = cx
            .read(|project| Ok((project.parts.get::<ProjectModel>()?.clone(), project.shared.get::<Localization>())))?;
        wait_for_saves(cx)?;
        let (names, problems) = ObjectNames::load(&model);
        for (file, error) in problems {
            tracing::error!("{}: {error}", text.format("HAVOK_Data_Havok_Object_Aliases_Fail_Read", &[&file]));
        }
        if *self == Self::Behavior {
            if let Err(error) = Bookmarks::load(cx) {
                cx.check()?;
                tracing::error!("{error}");
            }
        }
        cx.edit(|project| {
            HavokBank::close_all(project, self.id())?;
            if *self == Self::Behavior {
                Scripts::close_all(project)?;
            }
            let bank = project.parts.get_or_default::<HavokBank>();
            bank.names = names;
            bank.statuses.clear();
            HavokViews::reset(project, self.id())
        })
    }

    fn unload(&self, project: &mut Project) {
        let is_behavior = *self == Self::Behavior;
        let scripts = if is_behavior { Scripts::close_all(project) } else { Ok(()) };
        if let Err(error) = HavokBank::close_all(project, self.id()).and(scripts) {
            tracing::error!("The Havok files weren't closed: {error}");
        }
    }

    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let Ok(bank) = project.parts.get::<HavokBank>() else { return Vec::new() };
        let documents = project.documents();
        let text = project.shared.get::<Localization>();
        let mut unsaved = Vec::new();
        let mut add = |name: String, doc: DocId| {
            if documents.is_unsaved(doc) {
                unsaved.push(UnsavedFile { editor: self.id().to_owned(), name, doc: Some(doc) });
            }
        };
        for binder in bank.binders().filter(|binder| binder.is_in(self.id())) {
            add(format!("{} : {}", binder.path, text.get("HAVOK_Data_Unsaved_File_Actions")), binder.id);
            binder.open_files().for_each(|(entry, doc)| add(binder.title(entry), doc));
        }
        unsaved.sort_by_cached_key(|file| to_lower_invariant(&file.name));
        unsaved.extend(self.scripts(project).filter(|script| documents.is_unsaved(script.doc)).map(|script| {
            UnsavedFile { editor: self.id().to_owned(), name: script.name.clone(), doc: Some(script.doc) }
        }));
        unsaved
    }

    fn reveal(&self, project: &mut Project, view: u32, objects: &[u32]) {
        editor_ui::reveal(project, HistoryId { editor: self.id(), view }, objects);
    }

    fn show_step(&self, project: &mut Project, view: u32, docs: &[DocId]) {
        editor_ui::show_step(project, HistoryId { editor: self.id(), view }, docs);
    }

    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        editor_ui::navigate(project, self.id(), command)
    }

    fn save(&self, cx: &TaskContext, scope: SaveScope) -> Result<SaveReport> {
        saving::save(cx, self.id(), scope)
    }

    fn mark_unsaved(&self, project: &mut Project) {
        let Ok(bank) = project.parts.get::<HavokBank>() else { return };
        let binders = bank.binders().filter(|binder| binder.is_in(self.id()));
        let docs = binders.flat_map(|binder| binder.open_files().map(|(_, doc)| doc));
        let docs: Vec<_> = docs.chain(self.scripts(project).map(|script| script.doc)).collect();
        docs.into_iter().for_each(|doc| project.mark_unsaved(doc));
    }
}
