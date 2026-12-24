use ed_param::bank::ParamEditor;
use sb_contract::{AppError, Availability, Descriptor, Editor, Project, Result, SaveReport, SaveScope, TaskContext};
use sb_project::project_model;
use sb_settings::Localization;

use super::params::FaceParams;
use super::view::FaceView;

/// The editor's id.
pub(super) const EDITOR: &str = "facegen";

/// The FaceGen Editor as the host knows it. Its rows are those of the Param Editor, with their history and their saving.
#[derive(Debug)]
pub struct FaceGenEditor;

impl Editor for FaceGenEditor {
    fn id(&self) -> &'static str {
        EDITOR
    }

    fn available(&self, descriptor: &Descriptor) -> Availability {
        project_model::available(EDITOR, descriptor)
    }

    /// The params can still be on their way, as the editors load beside each other. Nothing here waits for them.
    fn load(&self, cx: &TaskContext) -> Result<()> {
        cx.edit(|project| {
            project.parts.insert(FaceView::default());
            Ok(())
        })
    }

    fn unload(&self, project: &mut Project) {
        project.parts.remove::<FaceView>();
    }

    // `unsaved` gives nothing: the params are listed by the Param Editor

    fn save(&self, cx: &TaskContext, _scope: SaveScope) -> Result<SaveReport> {
        // Its views have nothing to do with this editor
        ParamEditor.save(cx, SaveScope::All)
    }

    /// `select/<param>/<row ID>` shows a face.
    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        let ["select", param, id, ..] = command else {
            return Err(AppError::unsupported(format!("There is no \"{EDITOR}/{}\"", command.join("/"))));
        };
        let row = FaceParams::of(project)?.named(param).and_then(|doc| {
            let index = doc.rows_with_id(sb_params::parse_integer(id).ok()?).next()?;
            Some(doc.row_uid(index))
        });
        let Some(row) = row else {
            let words = project.shared.get::<Localization>();
            return Err(AppError::not_found(words.format("FACEGEN_Select_Missing_Row", &[param, id])));
        };
        project.parts.get::<FaceView>()?.show(project, Some(row))
    }
}
