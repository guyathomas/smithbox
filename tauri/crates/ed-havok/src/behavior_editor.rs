//! The Behavior Editor is two editors: that for the `.bhv` state machines of Armored Core VI, and that for the Havok files of all
//! other games. The host knows one.

use std::sync::Arc;

use sb_contract::{
    Availability, Descriptor, Editor, HistoryId, Project, ProjectType, Registry, Result, SaveReport, SaveScope,
    TaskContext, UnsavedFile,
};
use sb_project::project_model::{uses_bhv_behaviors, ProjectModel};

use crate::bank::{HavokEditor, BEHAVIOR};
use crate::bhv_backend::BhvEditor;

struct BehaviorEditor;

pub fn register(r: &mut Registry) {
    r.editor(Arc::new(BehaviorEditor));
}

fn editor_for(game: ProjectType) -> &'static dyn Editor {
    match uses_bhv_behaviors(game) {
        true => &BhvEditor,
        false => &HavokEditor::Behavior,
    }
}

fn editor_of(project: &Project) -> &'static dyn Editor {
    let model = project.parts.get::<ProjectModel>();
    editor_for(model.map_or(ProjectType::Undefined, |model| model.descriptor.project_type))
}

impl Editor for BehaviorEditor {
    fn id(&self) -> &'static str {
        BEHAVIOR
    }

    fn available(&self, descriptor: &Descriptor) -> Availability {
        editor_for(descriptor.project_type).available(descriptor)
    }

    fn load(&self, cx: &TaskContext) -> Result<()> {
        cx.read(|project| Ok(editor_of(project)))?.load(cx)
    }

    fn unload(&self, project: &mut Project) {
        editor_of(project).unload(project);
    }

    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        editor_of(project).unsaved(project)
    }

    fn save(&self, cx: &TaskContext, scope: SaveScope) -> Result<SaveReport> {
        cx.read(|project| Ok(editor_of(project)))?.save(cx, scope)
    }

    fn mark_unsaved(&self, project: &mut Project) {
        editor_of(project).mark_unsaved(project);
    }

    fn reveal(&self, project: &mut Project, view: u32, objects: &[u32]) {
        editor_of(project).reveal(project, view, objects);
    }

    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        editor_of(project).navigate(project, command)
    }

    fn refuse(&self, project: &Project, history: HistoryId) -> Option<String> {
        editor_of(project).refuse(project, history)
    }
}
