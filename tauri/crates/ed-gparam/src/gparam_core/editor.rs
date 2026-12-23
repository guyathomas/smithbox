use sb_contract::{
    Availability, Descriptor, DocId, Editor, Project, Result, SaveReport, SaveScope, TaskContext, UnsavedFile,
};
use sb_edit::Edit;
use sb_project::project_model::{self, ProjectModel};
use sb_settings::Localization;

use super::annotations::GparamAnnotations;
use super::files::{close, GparamFiles};
use super::saving::{pending_files, Which};
use super::EDITOR;

/// `Editor` of the contract. Files are opened by [`open`](super::open) when the user wants to see them.
pub struct GparamEditor;

impl Editor for GparamEditor {
    fn id(&self) -> &'static str {
        EDITOR
    }

    fn available(&self, descriptor: &Descriptor) -> Availability {
        project_model::available(EDITOR, descriptor)
    }

    fn load(&self, cx: &TaskContext) -> Result<()> {
        let (game, words) = cx.read(|project| {
            let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
            Ok((game, project.shared.get::<Localization>()))
        })?;
        let annotations = GparamAnnotations::load(game, &words);
        cx.edit(|project| {
            // What a load before this one left
            self.unload(project);
            project.parts.insert(annotations);
            project.parts.insert(GparamFiles::default());
            Ok(())
        })
    }

    fn unload(&self, project: &mut Project) {
        let docs: Vec<DocId> = match project.parts.get::<GparamFiles>() {
            Ok(files) => files.docs().map(|doc| doc.id).collect(),
            Err(_) => Vec::new(),
        };
        for doc in docs {
            if let Err(error) = close(project, doc) {
                tracing::error!("A GPARAM file wasn't closed: {error}");
            }
        }
        project.parts.remove::<GparamFiles>();
        project.parts.remove::<GparamAnnotations>();
    }

    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let unsaved = project.documents().unsaved(EDITOR);
        unsaved
            .map(|(doc, key)| UnsavedFile { editor: EDITOR.to_owned(), name: key.name().to_owned(), doc: Some(doc) })
            .collect()
    }

    fn save(&self, cx: &TaskContext, scope: SaveScope) -> Result<SaveReport> {
        sb_edit::save(cx, |project| match scope {
            SaveScope::All => pending_files(project, Which::Unsaved),
            // `script-gparam-ui` has the views. It gives the file that this one shows to `Which::One`
            SaveScope::Current { .. } => Ok(Vec::new()),
        })
    }

    fn mark_unsaved(&self, project: &mut Project) {
        let Ok(files) = project.parts.get::<GparamFiles>() else { return };
        let docs: Vec<_> = files.docs().map(|doc| doc.id).collect();
        docs.into_iter().for_each(|doc| project.mark_unsaved(doc));
    }
}
