use std::iter::once;
use std::sync::{Arc, Mutex, PoisonError};

use sb_contract::{Action, Changes, Description, Project, Result};
use sb_edit::Compound;
use sb_settings::Localization;

/// Several actions as one step, for the editors with a viewport. C#: `ViewportCompoundAction`.
///
/// They are undone in the order they were done, as in C#. So an action has to read the old value when it is made, as the
/// property actions of C# do. If it reads it when it runs, and an earlier action of the step changed the same value,
/// undo leaves what that one wrote. For such actions, and for entries of one list that are named by their index, use
/// [`Compound`]: it undoes the last one first.
///
/// Without a `label` the history list names the step from its actions. Actions that are `None` are left out. If none are
/// left there is no step to do.
pub fn viewport_compound(
    project: &Project,
    label: Option<Description>,
    actions: impl IntoIterator<Item = Option<Box<dyn Action>>>,
) -> Option<Box<dyn Action>> {
    let mut actions = actions.into_iter().flatten();
    let action = actions.next()?;
    let rest: Vec<_> = actions.collect();
    if rest.is_empty() && label.is_none() {
        return Some(action);
    }
    let others = rest.len();
    let first_name = Arc::new(Mutex::new(action.describe().name));
    let first: Box<dyn Action> = Box::new(Named { action, name: first_name.clone() });
    let actions = once(first).chain(rest).collect();
    Some(Box::new(ViewportCompound {
        actions: Compound::new(Description::default(), actions).undone_forward(),
        label,
        first_name,
        others,
        words: project.shared.get(),
    }))
}

struct ViewportCompound {
    actions: Compound,
    label: Option<Description>,
    first_name: Arc<Mutex<String>>,
    /// The number of actions after the first.
    others: usize,
    words: Arc<Localization>,
}

impl Action for ViewportCompound {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        self.actions.apply(project, redo)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.actions.undo(project)
    }

    fn describe(&self) -> Description {
        self.label.clone().unwrap_or_else(|| {
            let first = self.first_name.lock().unwrap_or_else(PoisonError::into_inner).clone();
            // The Model Editor has a key of its own with the same text
            Description::new(self.words.format("MAP_History_Compound", &[&first, &self.others]))
        })
    }
}

/// Tells the compound how its action is called. An action may know that only once it ran.
struct Named {
    action: Box<dyn Action>,
    name: Arc<Mutex<String>>,
}

impl Action for Named {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let changes = self.action.apply(project, redo)?;
        *self.name.lock().unwrap_or_else(PoisonError::into_inner) = self.action.describe().name;
        Ok(changes)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.action.undo(project)
    }

    fn describe(&self) -> Description {
        self.action.describe()
    }
}
