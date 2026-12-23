//! What event scripts give to other editors: which of them use a param row.
//!
//! No link of [`sb_core::reference_helpers::Link`] leads to an event script, so there is no `Resolver` here. Other editors get to
//! the lines with a value by the command `emevd/search/<value>`, and to a line by [`link_to`].

use sb_contract::services::used_by::{Subject, Use};
use sb_contract::services::UsedBy;
use sb_contract::{Project, Result, TaskContext};
use sb_scripts::emevd::Event;

use super::data::{EmevdData, EventFile};
use super::loading::EDITOR;
use super::reading::{in_parallel, read_files};
use super::script::{arg_name, id_of, BlockKind};
use super::value_roles::uses;

/// The command that shows a file, an event of it, or a line of that.
pub fn link_to(file: &str, event: Option<i64>, line: Option<usize>) -> String {
    let mut command = format!("{EDITOR}/select/{file}");
    if let Some(event) = event {
        command.push_str(&format!("/{event}"));
        if let Some(line) = line {
            command.push_str(&format!("/{line}"));
        }
    }
    command
}

pub struct EmevdUses;

impl UsedBy for EmevdUses {
    /// Reads every event file, also those that nobody has opened. Also finds rows that are passed on by an Initialize Event.
    fn uses(&self, cx: &TaskContext, subject: &Subject) -> Result<Vec<Use>> {
        let Subject::ParamRow { param, id } = subject else { return Ok(Vec::new()) };
        let files = cx.read(|project| {
            let data = EmevdData::of(project).ok();
            Ok(data.map(|data| data.files().iter().map(|file| file.id).collect::<Vec<_>>()).unwrap_or_default())
        })?;
        read_files(cx, &files)?;
        let found = in_parallel(&files, |file| {
            cx.check()?;
            // One at a time, so that edits needn't wait for all of them
            cx.read(|project| Ok(uses_in(project, *file, param, i64::from(*id))))
        });
        Ok(found.into_iter().collect::<Result<Vec<_>>>()?.concat())
    }
}

fn uses_in(project: &Project, file: u32, param: &str, id: i64) -> Vec<Use> {
    // One that was closed meanwhile, or can't be read, has none
    let Ok(data) = EmevdData::of(project) else { return Vec::new() };
    let Some((file, content)) = data.file(file).ok().and_then(|file| Some((file, file.content()?))) else {
        return Vec::new();
    };
    let layouts = data.layouts(content);
    let find = |from: &EventFile, id: i64| -> Option<(u32, &Event)> {
        let (file, event) = data.resolve(from, id)?;
        Some((file.id, event.event()))
    };
    let find = |from: u32, id: i64| find(data.file(from).ok()?, id);
    let mut found = Vec::new();
    for event in content.events() {
        let event = event.event();
        let script = data.script(content, event);
        for line in &script.lines {
            let is_wanted = |arg: &&_| {
                let arg: &sb_scripts::emevd::DecodedArg = arg;
                if id_of(arg.value) != id || line.param(arg.offset).is_some() {
                    return false;
                }
                match line.param_name(arg) {
                    Some(name) => name == param,
                    None if line.kind != BlockKind::Call => false,
                    None => uses(layouts, file.id, line, arg, &find)
                        .iter()
                        .any(|used| used.line.param_name(&used.arg) == Some(param)),
                }
            };
            if let Some(arg) = line.args().iter().find(is_wanted) {
                found.push(Use {
                    editor: EDITOR.to_owned(),
                    text: format!("{} › {} › {}: {}", file.name, event.id, line.name(), arg_name(arg)),
                    command: Some(link_to(&file.name, Some(event.id), Some(line.index))),
                });
            }
        }
    }
    found
}
