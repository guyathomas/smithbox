//! Copied generators and variables. They can be pasted into any behavior file of the same version of Havok, in every project.

use std::sync::Arc;

use sb_contract::{AppError, DocId, Registry, Result};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::super::state::Kept;
use super::super::{index_of, text, Shown};
use super::forms::{Page, Values};
use super::{act, Made};
use crate::bank::{file_name, HavokBank};
use crate::behavior_ops::{BehaviorEdit, GeneratorSnapshot, PastePlan, VariableSnapshot};
use crate::doc_model::{gone, HavokMeta, Place};

pub(super) fn register(r: &mut Registry) {
    r.query("behavior/copy", |project, args: CopyBehavior| copy(&Shown::need(project, args.view)?, &args.objects));
    r.task("behavior/paste", |cx, args: PasteBehavior| {
        let is_other = cx.read(|project| {
            let shown = Shown::need(project, args.view)?;
            let copied = copied(&shown)?;
            Ok(!copied.snapshots.is_empty() && copied.here(&shown).is_none())
        })?;
        if is_other {
            return Ok(BehaviorPaste::Asks);
        }
        act(&cx, args.view, "HAVOK_BehaviorActions_Paste", |shown, edit| {
            let target = args.target.and_then(|target| shown.place(target));
            paste(shown, edit, target.as_ref())
        })?;
        Ok(BehaviorPaste::Done)
    });
}

/// Copies clips, selectors and state machines, or a variable. Gives how many.
#[derive(Debug, Clone, Deserialize, TS)]
struct CopyBehavior {
    view: u32,
    objects: Vec<u32>,
}

#[derive(Debug, Clone, Deserialize, TS)]
struct PasteBehavior {
    view: u32,
    /// What is selected, for all but variables.
    target: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
enum BehaviorPaste {
    Done,
    /// The copies are from another file: the dialog `Paste` says first what this one lacks.
    Asks,
}

#[derive(Debug, Clone, Default)]
struct Copies(Option<Arc<Copied>>);

#[derive(Debug)]
struct Copied {
    /// The project and the file.
    from: (String, DocId),
    /// What was copied in that file.
    generators: Vec<Kept>,
    /// The same as it was then, for other files.
    snapshots: Vec<GeneratorSnapshot>,
    variables: Vec<VariableSnapshot>,
    /// The binder and the file.
    label: String,
}

fn from(shown: &Shown) -> (String, DocId) {
    (format!("{:?}", shown.project.id), shown.doc.id)
}

fn copied(shown: &Shown) -> Result<Arc<Copied>> {
    let nothing = || AppError::refused(text(shown.project, "HAVOK_UI_Nothing_Copied", &[]));
    shown.project.shared.get::<Copies>().0.clone().ok_or_else(nothing)
}

impl Copied {
    /// The generators, when they are of the file that is shown and still there.
    fn here(&self, shown: &Shown) -> Option<Vec<Place>> {
        if self.from != from(shown) {
            return None;
        }
        self.generators.iter().map(|kept| shown.now(kept)).collect()
    }
}

fn copy(shown: &Shown, ids: &[u32]) -> Result<usize> {
    let behavior = shown.behavior();
    let places = shown.get_all(ids)?;
    let meta = HavokMeta::of(&shown.project.shared);
    let (names, objects): (Vec<_>, Vec<_>) = places.into_iter().partition(|place| shown.is_name(place));
    let generators: Vec<_> = objects.into_iter().filter(|object| behavior.is_transferable(object)).collect();
    let snapshots = generators.iter().map(|object| behavior.snapshot(object, &meta)).collect::<Result<Vec<_>>>()?;
    let variables: Vec<_> =
        names.iter().filter_map(index_of).filter_map(|index| behavior.snapshot_variable(index)).collect();
    let count = snapshots.len() + variables.len();
    if count == 0 {
        return Ok(0);
    }
    let (binder, file) = shown.project.parts.get::<HavokBank>()?.file(shown.file)?;
    let copied = Copied {
        from: from(shown),
        generators: generators.into_iter().map(|object| Kept::new(shown.doc, object)).collect(),
        snapshots,
        variables,
        label: format!("{}/{}", binder.name, file_name(&file.name)),
    };
    shown.project.shared.update(|copies: &mut Copies| copies.0 = Some(Arc::new(copied)));
    tracing::info!("{}", text(shown.project, "HAVOK_BehaviorActions_Copied", &[&count.to_string()]));
    Ok(count)
}

/// Pastes what can be. Why the rest can't is said, and it is a failure when that is all.
fn paste(shown: &Shown, edit: &mut BehaviorEdit, target: Option<&Place>) -> Result<Made> {
    let copied = copied(shown)?;
    let (mut made, mut errors) = (Vec::new(), Vec::new());
    for variable in &copied.variables {
        match edit.run(|op| op.paste_variable(variable)) {
            Ok(index) => made.push(Made::Variable(index)),
            Err(error) => errors.push(error),
        }
    }
    for object in copied.here(shown).unwrap_or_default() {
        let now = |place: &Place| edit.now(place);
        let (Some(object), target) = (now(&object), target.and_then(now)) else {
            errors.push(gone());
            continue;
        };
        match edit.run(|op| op.paste(&object, target.as_ref())) {
            Ok(copy) => made.push(Made::Object(copy)),
            Err(error) => errors.push(error),
        }
    }
    finish(shown, made, errors)
}

fn finish(shown: &Shown, made: Vec<Made>, errors: Vec<AppError>) -> Result<Made> {
    let mut errors = errors.into_iter();
    let Some(first) = made.into_iter().next() else {
        let nothing = || AppError::refused(text(shown.project, "HAVOK_CrossPaste_Nothing", &[]));
        return Err(errors.next().unwrap_or_else(nothing));
    };
    for error in errors {
        tracing::error!("{}", error.message);
    }
    Ok(first)
}

pub(super) fn describe(page: &mut Page, values: &Values, target: Option<&Place>) -> Result<()> {
    let (shown, behavior) = (page.shown, page.shown.behavior());
    let copied = copied(shown)?;
    let labels = copied.snapshots.iter().map(|snapshot| &*snapshot.label).collect::<Vec<_>>().join(", ");
    page.plain("HAVOK_CrossPaste_Source", &[&copied.label, &labels]);
    let target = target.map_or_else(|| "-".to_owned(), |target| behavior.outline_label(target));
    page.plain("HAVOK_CrossPaste_Target", &[&target]);
    let words = shown.project.shared.get::<Localization>();
    let plan = match behavior.plan_paste(&copied.snapshots, &words) {
        Ok(plan) => plan,
        Err(error) => {
            page.line(super::forms::BehaviorFormTone::Error, error.message);
            page.form.can_apply = false;
            return Ok(());
        }
    };
    let notes = plan.notes(&words);
    let PastePlan { events, variables, character_properties, .. } = plan;
    for (key, heading, names) in [
        ("events", "HAVOK_CrossPaste_Events_Header", events),
        ("variables", "HAVOK_CrossPaste_Variables_Header", variables),
    ] {
        let count = names.len().to_string();
        page.heading(heading, &[&count]);
        if names.is_empty() {
            page.muted("HAVOK_CrossPaste_None_Missing", &[]);
        } else {
            page.ticks(values, key, page.words(heading, &[&count]), names);
        }
    }
    page.heading("HAVOK_CrossPaste_Notes_Header", &[]);
    page.notes(notes.into_iter().map(Into::into).collect());
    if !character_properties.is_empty() {
        page.muted("HAVOK_CrossPaste_Lost", &[&character_properties.join(", ")]);
    }
    page.muted("HAVOK_CrossPaste_Unticked_Note", &[]);
    Ok(())
}

pub(super) fn apply(shown: &Shown, edit: &mut BehaviorEdit, values: &Values, target: Option<&Place>) -> Result<Made> {
    let copied = copied(shown)?;
    let words = shown.project.shared.get::<Localization>();
    let plan = shown.behavior().plan_paste(&copied.snapshots, &words)?;
    let (events, variables) = (values.ticked("events", &plan.events), values.ticked("variables", &plan.variables));
    let pasted = edit.paste_snapshots(&copied.snapshots, target, &events, &variables);
    let counts = [pasted.objects.len(), events.len(), variables.len()].map(|count| count.to_string());
    let made = finish(shown, pasted.objects.into_iter().map(Made::Object).collect(), pasted.errors)?;
    tracing::info!("{}", text(shown.project, "HAVOK_CrossPaste_Done", &[&counts[0], &counts[1], &counts[2]]));
    Ok(made)
}
