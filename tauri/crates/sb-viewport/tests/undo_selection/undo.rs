//! Random work on three maps, compared with C#'s `ViewportActionManager` after everything that is done.

use sb_contract::*;
use sb_edit::*;
use sb_viewport::viewport_compound;
use serde::Deserialize;

use crate::maps::*;
use crate::{lines, read};

/// An action: a name and what it sets, or a compound with a label or without, and its actions.
#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Spec {
    name: String,
    label: Option<String>,
    sets: Vec<(usize, i32)>,
    vague: bool,
    children: Option<Vec<Option<Spec>>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Line {
    r#do: String,
    action: Option<Spec>,
    /// The number of a step from the next one on, or of a map.
    #[serde(default)]
    index: usize,
    #[serde(flatten)]
    after: Option<After>,
}

/// What there is afterwards.
#[derive(Deserialize, Debug, PartialEq)]
#[serde(rename_all = "PascalCase")]
struct After {
    undo: Vec<String>,
    redo: Vec<String>,
    values: [i32; 9],
    /// For each map how many steps touch it.
    touching: [usize; 3],
    #[serde(default)]
    can_undo: bool,
    #[serde(default)]
    can_redo: bool,
}

fn build(project: &Project, spec: &Spec) -> Option<Box<dyn Action>> {
    let Some(children) = &spec.children else {
        return Some(Box::new(SetValues { is_vague: spec.vague, ..SetValues::new(&spec.name, &spec.sets) }));
    };
    let children: Vec<_> =
        children.iter().map(|child| child.as_ref().and_then(|child| build(project, child))).collect();
    viewport_compound(project, spec.label.as_ref().map(Description::new), children)
}

fn after(project: &mut Project) -> After {
    let docs = maps(project).docs.clone();
    let steps = project.steps(HISTORY);
    let is_free = steps.refused.is_none();
    let [undo, redo] = names(project);
    After {
        can_undo: is_free && !undo.is_empty(),
        can_redo: is_free && !redo.is_empty(),
        undo,
        redo,
        values: maps(project).values,
        touching: [0, 1, 2].map(|map| project.count_touching(docs[map])),
    }
}

/// What C# gives no value for: refused, and nothing to undo.
fn done<T>(result: Result<T>) {
    if let Err(error) = result {
        assert_eq!(error, AppError::refused("loading"));
    }
}

#[test]
fn the_same_history_after_every_step() {
    let lines = lines("undo.jsonl");
    let lines: Vec<Line> = lines.iter().map(|line| read(line)).collect();
    let sessions: Vec<_> = lines.split(|line| line.r#do == "end").filter(|session| !session.is_empty()).collect();
    assert_eq!(sessions.len(), 6);
    for (number, session) in sessions.into_iter().enumerate() {
        assert!(session.len() > 80);
        with_maps(|project| {
            let mut taken = None;
            for (index, line) in session.iter().enumerate() {
                let version = project.steps(HISTORY).version;
                let before = names(project);
                run(project, line, &mut taken);
                let at = format!("session {number}, line {index}: {}", line.r#do);
                assert_eq!(Some(after(project)), line.after, "{at}");
                assert!(is_announced(project, version) || names(project) == before, "{at}: nobody is told");
            }
        });
    }
}

fn run(project: &mut Project, line: &Line, taken: &mut Option<TakenHistory>) {
    let docs = maps(project).docs.clone();
    let action = |project: &Project| build(project, line.action.as_ref().unwrap()).unwrap();
    match line.r#do.as_str() {
        "execute" => {
            let action = action(project);
            done(project.execute(HISTORY, action));
        }
        "applied" => {
            let mut action = action(project);
            let changes = action.apply(project, false).unwrap();
            project.push_done(HISTORY, action, changes).unwrap();
        }
        "undo" => done(project.undo(HISTORY)),
        "redo" => done(project.redo(HISTORY)),
        "undo all" => {
            if let Some(oldest) = project.steps(HISTORY).undo.last() {
                done(project.undo_to(HISTORY, oldest.id));
            }
        }
        "undo to" => done(project.undo_to(HISTORY, project.steps(HISTORY).undo[line.index].id)),
        "redo to" => done(project.redo_to(HISTORY, project.steps(HISTORY).redo[line.index].id)),
        "drop" => {
            let count = project.count_touching(docs[line.index]);
            assert_eq!(project.drop_touching(docs[line.index]), Ok(count));
        }
        "keep" => project.keep_only(HISTORY, &[docs[line.index]]).unwrap(),
        "take" => *taken = Some(project.take(HISTORY).unwrap()),
        "restore" => project.restore(HISTORY, taken.take().unwrap()).unwrap(),
        "clear" => project.forget(HISTORY).unwrap(),
        "lock" => {
            let refused = &mut maps(project).refused;
            *refused = refused.is_none().then(|| "loading".to_owned());
        }
        other => panic!("{other}"),
    }
}
