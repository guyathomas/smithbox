use std::collections::HashSet;
use std::hash::Hash;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result, Reveal};

use super::history::broke;

/// Several actions as one step. When one fails, those before it are taken back, so that the data is as it was.
///
/// For actions that are known beforehand. When each one depends on what the last one did, use [`Edit::group`](super::Edit::group).
pub struct Compound {
    pub description: Description,
    actions: Vec<Box<dyn Action>>,
    forward: bool,
}

impl Compound {
    pub fn new(description: Description, actions: Vec<Box<dyn Action>>) -> Self {
        Self { description, actions, forward: false }
    }

    /// Undoes the actions in the order they were done, as `ViewportCompoundAction.cs` does. Others undo the last one first.
    #[must_use]
    pub fn undone_forward(self) -> Self {
        Self { forward: true, ..self }
    }

    pub fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }

    /// Runs the actions in this order; after a failure, or a panic, `back` is run for those that worked, the last one first.
    fn run(
        &mut self,
        project: &mut Project,
        order: &[usize],
        run: impl Fn(&mut dyn Action, &mut Project) -> Result<Changes>,
        back: impl Fn(&mut dyn Action, &mut Project) -> Result<Changes>,
    ) -> Result<Changes> {
        let mut all = Merged::default();
        for (n, index) in order.iter().enumerate() {
            let result = catch_unwind(AssertUnwindSafe(|| run(&mut *self.actions[*index], project)));
            let error = match result {
                Ok(Ok(changes)) => {
                    all.add(changes);
                    continue;
                }
                Ok(Err(error)) => Ok(error),
                Err(panic) => Err(panic),
            };
            let mut failed: Vec<AppError> = Vec::new();
            for index in order[..n].iter().rev() {
                match catch_unwind(AssertUnwindSafe(|| back(&mut *self.actions[*index], project))) {
                    Ok(result) => failed.extend(result.err()),
                    Err(_) => failed.push(AppError::internal("Something went wrong inside Smithbox")),
                }
            }
            if !failed.is_empty() {
                broke(project, all.docs.list);
            }
            match error {
                Ok(error) => return Err(with_failures(error, &failed)),
                Err(panic) => resume_unwind(panic),
            }
        }
        Ok(all.into())
    }

    fn undo_order(&self) -> Vec<usize> {
        let count = self.actions.len();
        if self.forward {
            (0..count).collect()
        } else {
            (0..count).rev().collect()
        }
    }
}

impl Action for Compound {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let order: Vec<_> = (0..self.actions.len()).collect();
        self.run(project, &order, |action, project| action.apply(project, redo), |action, project| action.undo(project))
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let order = self.undo_order();
        self.run(project, &order, |action, project| action.undo(project), |action, project| action.apply(project, true))
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// The first error stays the one that is shown.
pub(super) fn with_failures(mut error: AppError, failed: &[AppError]) -> AppError {
    for other in failed.iter().rev() {
        error = error.with_details(format!("Couldn't put it back: {other}"));
    }
    error
}

/// What several actions changed together.
#[derive(Default)]
pub(super) struct Merged {
    pub docs: Unique<DocId>,
    ids: Unique<u32>,
    any_id: bool,
    reveal: Option<(Reveal, Unique<u32>)>,
}

impl Merged {
    /// Selections in the same view are joined; of others the last one counts.
    pub fn add(&mut self, next: Changes) {
        let reveal = next.reveal;
        self.add_step(Changes { reveal: None, ..next });
        let Some(mut new) = reveal else { return };
        let mut objects = match self.reveal.take() {
            Some((old, objects)) if (old.editor, old.view) == (new.editor, new.view) => objects,
            _ => Unique::default(),
        };
        objects.extend(std::mem::take(&mut new.objects));
        self.reveal = Some((new, objects));
    }

    /// For steps one after another, where only the last selection stays.
    pub fn add_step(&mut self, next: Changes) {
        self.docs.extend(next.docs);
        match next.ids {
            ChangedIds::All => self.any_id = true,
            ChangedIds::These(ids) => self.ids.extend(ids),
        }
        if let Some(mut reveal) = next.reveal {
            let mut objects = Unique::default();
            objects.extend(std::mem::take(&mut reveal.objects));
            self.reveal = Some((reveal, objects));
        }
    }
}

impl From<Merged> for Changes {
    fn from(all: Merged) -> Self {
        Self {
            docs: all.docs.list,
            ids: if all.any_id { ChangedIds::All } else { ChangedIds::These(all.ids.list) },
            reveal: all.reveal.map(|(reveal, objects)| Reveal { objects: objects.list, ..reveal }),
        }
    }
}

/// Each once, in the order they came first.
pub(super) struct Unique<T> {
    pub list: Vec<T>,
    seen: HashSet<T>,
}

impl<T> Default for Unique<T> {
    fn default() -> Self {
        Self { list: Vec::new(), seen: HashSet::new() }
    }
}

impl<T: Copy + Eq + Hash> Unique<T> {
    pub fn extend(&mut self, items: impl IntoIterator<Item = T>) {
        let seen = &mut self.seen;
        self.list.extend(items.into_iter().filter(|item| seen.insert(*item)));
    }
}
