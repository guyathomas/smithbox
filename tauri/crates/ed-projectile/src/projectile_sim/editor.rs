use ed_param::bank::{Bank, ParamDoc, ParamEditor};
use ed_param::ui_shell_lists::{RowJump, RowLink};
use sb_contract::{AppError, Availability, Descriptor, Editor, Project, Result, SaveReport, SaveScope, TaskContext};
use sb_project::project_model;
use sb_settings::Localization;

use super::params::{is_bullet_param, is_spell_param, ProjectileParams};
use super::simulator::Simulator;

/// The editor's id.
pub(super) const EDITOR: &str = "projectile";

/// The Projectile Editor as the host knows it. Its rows are those of the Param Editor, with their history and their saving.
#[derive(Debug)]
pub struct ProjectileEditor;

impl RowLink for ProjectileEditor {
    fn accepts(&self, doc: &ParamDoc) -> bool {
        is_bullet_param(doc) || is_spell_param(doc)
    }

    fn target(&self, _bank: &Bank, doc: &ParamDoc, index: usize) -> Option<RowJump> {
        let id = doc.param().rows().get(index)?.id;
        Some(RowJump {
            label: "PARAM_RowWindow_Context_Action_Open_In_Projectile_Editor".into(),
            command: format!("{EDITOR}/select/{}/{id}", doc.name),
        })
    }
}

impl Editor for ProjectileEditor {
    fn id(&self) -> &'static str {
        EDITOR
    }

    fn available(&self, descriptor: &Descriptor) -> Availability {
        project_model::available(EDITOR, descriptor)
    }

    /// The params can still be on their way, as the editors load beside each other. Nothing here waits for them.
    fn load(&self, cx: &TaskContext) -> Result<()> {
        cx.edit(|project| {
            project.parts.insert(Simulator::default());
            project.parts.insert(crate::ui::Search::default());
            Ok(())
        })
    }

    fn unload(&self, project: &mut Project) {
        project.parts.remove::<Simulator>();
        project.parts.remove::<crate::ui::Search>();
    }

    // `unsaved` gives nothing: the params are listed by the Param Editor

    fn save(&self, cx: &TaskContext, _scope: SaveScope) -> Result<SaveReport> {
        // Its views have nothing to do with those of this editor
        ParamEditor.save(cx, SaveScope::All)
    }

    /// `select/<param>/<row ID>` shows a row of a bullet or spell param.
    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        let ["select", param, id, ..] = command else {
            return Err(AppError::unsupported(format!("There is no \"{EDITOR}/{}\"", command.join("/"))));
        };
        let params = ProjectileParams::of(project)?;
        let row = params.shown().into_iter().find(|doc| doc.name.eq_ignore_ascii_case(param)).and_then(|doc| {
            let index = doc.rows_with_id(sb_params::parse_integer(id).ok()?).next()?;
            Some(doc.row_uid(index))
        });
        let Some(row) = row else {
            let words = project.shared.get::<Localization>();
            return Err(AppError::not_found(words.format("PROJECTILE_Select_Missing_Row", &[param, id])));
        };
        project.parts.get::<Simulator>()?.select(project, row)
    }
}
