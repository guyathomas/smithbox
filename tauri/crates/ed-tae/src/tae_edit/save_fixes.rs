//! What can be done about the problems that a save would write (`TimeActEditorScreen.CheckBeforeSave`). A save itself never
//! stops to ask: it lists them. The page can ask before, and fix them.

use sb_contract::{Action, Changes, Project, Result, SaveScope};
use sb_edit::{Compound, Edit};
use sb_settings::localization::Argument;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::actions::{described, GroupEvents, ReorderAnimations};
use super::{history, info, words, TimeActViews};
use crate::tae_data::{save_issues, SaveFix};

/// How many problems are listed.
const MOST_LISTED: usize = 12;

/// What a save of one view's source would write, or of all of them without a view.
#[derive(Debug, Clone, Copy, Default, Deserialize, TS)]
pub struct OfSave {
    pub view: Option<u32>,
}

impl OfSave {
    fn scope(self) -> SaveScope {
        self.view.map_or(SaveScope::All, |view| SaveScope::Current { view })
    }
}

/// The problems with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct SaveProblems {
    pub count: usize,
    /// How many of them can be fixed here.
    pub fixable: usize,
    /// The first ones, and how many more there are.
    pub lines: Vec<String>,
}

pub(super) fn problems(project: &Project, of: OfSave) -> Result<SaveProblems> {
    let issues = save_issues(project, of.scope())?;
    let (count, fixable) = (issues.len(), issues.iter().filter(|issue| issue.fix.is_some()).count());
    let mut lines: Vec<_> = issues.into_iter().take(MOST_LISTED).map(|issue| issue.message).collect();
    if count > MOST_LISTED {
        lines.push(words(project, "TAE_SaveCheck_More_Issues", &[&(count - MOST_LISTED)]));
    }
    Ok(SaveProblems { count, fixable, lines })
}

/// Fixes those that can be, as one step in the history of the active view.
pub(super) fn fix(project: &mut Project, of: OfSave) -> Result<Option<Changes>> {
    project.take_back()?;
    let view = project.parts.get::<TimeActViews>()?.active();
    let mut actions: Vec<Box<dyn Action>> = Vec::new();
    let mut objects = Vec::new();
    for issue in save_issues(project, of.scope())? {
        let action = match issue.fix {
            Some(SaveFix::SortAnimations) => {
                ReorderAnimations::sorted(project, view, issue.entry)?.map(|sort| Box::new(sort) as Box<dyn Action>)
            }
            Some(SaveFix::GroupEvents { animation }) => {
                GroupEvents::new(project, view, animation)?.map(|group| Box::new(group) as Box<dyn Action>)
            }
            None => None,
        };
        objects.extend(action.is_some().then_some(issue.entry));
        actions.extend(action);
    }
    if actions.is_empty() {
        return Ok(None);
    }
    let count = actions.len();
    let count: &dyn Argument = &count;
    let description = described(project, words(project, "TAE_History_Save_Check_Fixes", &[count]), objects);
    let changes = project.execute(history(view), Box::new(Compound::new(description, actions)))?;
    info(project, "TAE_SaveCheck_Fixed", &[count]);
    Ok(Some(changes))
}
