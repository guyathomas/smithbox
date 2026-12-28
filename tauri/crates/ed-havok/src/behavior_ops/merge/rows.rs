//! Virtual rows for field and list decisions. Selection goes to the corresponding live
//! variable, event, modifier or outline node.
use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{ListRow, ListSource, Project, Result};
use serde::Deserialize;
use serde_json::Value as Json;

use crate::behavior_tools::show_object;
use crate::behavior_ui::{show_name, BehaviorContents, Shown};
use crate::editor_ui::args;

use super::plan::{BehaviorMergeChoice, BehaviorMergeKind, Owner, Rule};
use super::{work, BehaviorMergeRun, Review};

pub(super) struct Rows;

#[derive(Clone, Deserialize)]
struct Filter {
    review: BehaviorMergeRun,
    group: Option<BehaviorMergeKind>,
    text: String,
    #[serde(default)]
    unresolved: bool,
    #[serde(default)]
    selected: bool,
}

impl Filter {
    fn plan<'a>(&self, project: &'a Project) -> Result<Option<&'a Review>> {
        let id = self.review;
        Ok(work(project, id.view)?.review.as_ref().filter(|r| r.run == id.run && r.revision == id.revision))
    }
}

impl ListSource for Rows {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let filter: Filter = args(of)?;
        let Some(review) = filter.plan(project)? else { return Ok(ListContent::default()) };
        let text = filter.text.to_lowercase();
        let mut rows = Vec::new();
        for (i, c) in review.plan.changes.iter().enumerate() {
            if filter.group.is_some_and(|group| group != c.kind()) {
                continue;
            }
            let effective = review.choices.effective(i, c);
            if filter.unresolved && effective != BehaviorMergeChoice::Default {
                continue;
            }
            if filter.selected && effective != BehaviorMergeChoice::Theirs {
                continue;
            }
            if !text.is_empty()
                && ![&c.owner.text(), &c.path].into_iter().chain(&c.values).any(|s| s.to_lowercase().contains(&text))
            {
                continue;
            }
            rows.push(i as u32);
        }
        Ok(ListContent { rows, docs: vec![review.target.doc] })
    }

    fn rows(&self, project: &Project, of: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let filter: Filter = args(of)?;
        let Some(review) = filter.plan(project)? else { return Ok(ids.iter().copied().map(ListRow::gone).collect()) };
        let row = |&id: &u32| {
            let i = id as usize;
            let Some(c) = review.plan.changes.get(i) else { return ListRow::gone(id) };
            let pick = review.choices.effective(i, c);
            let chosen = review.choices.rows.get(&i).copied().unwrap_or_default();
            let owner = review.choices.items.get(&c.owner).copied().unwrap_or_default();
            let kind = match c.rule {
                Rule::Always => "Automatic",
                Rule::Conflict => "Conflict",
                Rule::Optional(true) => "Include",
                Rule::Optional(false) => "Exclude",
            };
            let [base, mine, theirs] = c.values.clone();
            ListRow::new(
                id,
                vec![
                    format!("{:?}", c.kind()),
                    c.owner.text(),
                    c.path.clone(),
                    base,
                    mine,
                    theirs,
                    format!("{pick:?}"),
                    format!("{chosen:?}"),
                    format!("{owner:?}"),
                    kind.into(),
                ],
            )
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let filter: Filter = args(of)?;
        let review = filter.review.check(project)?;
        let Some(id) = selection.active.or(selection.ids.first().copied()) else { return Ok(()) };
        let Some(change) = review.plan.changes.get(id as usize) else { return Ok(()) };
        let view = filter.review.view;
        let file = Shown::need(project, view)?;
        let (kind, index) = match change.owner.clone() {
            Owner::Object(place, _) => return show_object(project, view, &place),
            Owner::Event(name) => (BehaviorContents::Events, file.behavior().find_event(&name)),
            Owner::Variable(name) => (BehaviorContents::Variables, file.behavior().find_variable(&name)),
        };
        if let Some(i) = index {
            show_name(project, view, kind, i)?
        }
        Ok(())
    }
}
