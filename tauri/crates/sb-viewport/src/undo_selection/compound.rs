use std::sync::Arc;

use sb_contract::{Action, Changes, Description, Project, Result};
use sb_edit::Compound;
use sb_settings::Localization;

/// Several actions as one step, for the editors with a viewport. C#: `ViewportCompoundAction`.
///
/// Undo takes the last action back first. C# takes back the first one first, which is wrong where an action works with what
/// an earlier one left (tauri/docs/undo-order.md).
///
/// Without a `label` the history list names the step from its actions. Actions that are `None` are left out. If none are
/// left there is no step to do.
pub fn viewport_compound(
    project: &Project,
    label: Option<Description>,
    actions: impl IntoIterator<Item = Option<Box<dyn Action>>>,
) -> Option<Box<dyn Action>> {
    let mut actions: Vec<_> = actions.into_iter().flatten().collect();
    match (label, actions.len()) {
        (_, 0) => None,
        (Some(label), _) => Some(Box::new(Compound::new(label, actions))),
        (None, 1) => actions.pop(),
        (None, _) => {
            let actions = Compound::new(Description::default(), actions);
            Some(Box::new(Unlabelled { actions, words: project.shared.get() }))
        }
    }
}

/// Is called after its first action, which may know its own name only once it ran.
struct Unlabelled {
    actions: Compound,
    words: Arc<Localization>,
}

impl Action for Unlabelled {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        self.actions.apply(project, redo)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.actions.undo(project)
    }

    fn describe(&self) -> Description {
        let Some((first, others)) = self.actions.actions().split_first() else { return Description::default() };
        // The Model Editor has a key of its own with the same text
        Description::new(self.words.format("MAP_History_Compound", &[&first.describe().name, &others.len()]))
    }
}
