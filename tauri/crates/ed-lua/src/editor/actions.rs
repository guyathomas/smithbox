//! What can be undone: another text of a script, and what makes, moves and removes whole scripts and binders.

use std::mem::swap;
use std::sync::Arc;

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result, Reveal};
use sb_edit::Edit;

use super::containers::{no_container, no_script, Contents, LuaBank, LuaText, ScriptContent};
use super::{text, EDITOR, HISTORY, VIEW};

fn reveal(script: u32) -> Option<Reveal> {
    Some(Reveal { editor: EDITOR, view: VIEW, objects: vec![script] })
}

/// Gives a script another text, as a step of the undo. `false` when it has that text already.
pub fn set_text(project: &mut Project, script: u32, new: String) -> Result<bool> {
    let of_script = project.parts.get::<LuaBank>()?.script(script)?;
    let old = of_script.text().ok_or_else(no_script)?;
    if old.as_str() == new {
        return Ok(false);
    }
    let name = text(project, "LUA_Edit_Step", &[&of_script.entry_name]);
    let action = SetText { name, script, other: LuaText::new(new) };
    project.execute(HISTORY, Box::new(action))?;
    Ok(true)
}

struct SetText {
    name: String,
    script: u32,
    other: Arc<LuaText>,
}

impl SetText {
    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let bank = project.parts.get_mut::<LuaBank>()?;
        let script = bank.scripts.get_mut(&self.script).ok_or_else(no_script)?;
        let ScriptContent::Text(text) = &mut script.content else { return Err(no_script()) };
        swap(text, &mut self.other);
        script.revision += 1;
        Ok(Changes { docs: vec![script.container], ids: ChangedIds::These(vec![self.script]), reveal: None })
    }
}

impl Action for SetText {
    fn independent_object(&self) -> Option<u32> {
        Some(self.script)
    }

    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let changes = self.swap(project)?;
        Ok(Changes { reveal: reveal(self.script).filter(|_| redo), ..changes })
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        Ok(Changes { reveal: reveal(self.script), ..self.swap(project)? })
    }

    fn describe(&self) -> Description {
        Description::new(self.name.clone())
    }
}

/// A change to the list of the binders, or to the scripts and goals of one.
pub(super) enum Change {
    /// A script of a binder, at this place.
    Script { script: u32, index: usize },
    /// The other goals of a binder. The same both ways.
    Goals { doc: DocId, goals: Option<Arc<Vec<sb_scripts::luainfo::Goal>>> },
    /// A binder of the list. One that has a file in the project and is out is deleted by the next save.
    Container { doc: DocId },
    /// The project's file in place of the game's. The next save deletes it when it is out.
    Override { doc: DocId },
}

pub(super) struct ChangeFiles {
    name: String,
    change: Change,
    /// Whether it puts something in or takes it out.
    puts_in: bool,
}

/// Does it. A group makes one step of several.
pub(super) fn change_files(project: &mut Project, name: &str, change: Change, puts_in: bool) -> Result<Changes> {
    project.execute(HISTORY, Box::new(ChangeFiles { name: name.to_owned(), change, puts_in }))
}

impl ChangeFiles {
    fn put(&mut self, project: &mut Project, is_in: bool) -> Result<Changes> {
        let is_whole = matches!(self.change, Change::Container { .. } | Change::Override { .. });
        if is_whole && project.is_saving() {
            // Whether a binder has a file is only known when the save is over
            return Err(AppError::conflict(text(project, "LUA_Core_Being_Saved", &[])));
        }
        let bank = project.parts.get_mut::<LuaBank>()?;
        let (doc, ids, shown) = match &mut self.change {
            Change::Script { script, index } => {
                let doc = bank.scripts.get(script).ok_or_else(no_script)?.container;
                let container = bank.containers.get_mut(&doc).ok_or_else(no_container)?;
                let Contents::Read(scripts) = &mut container.contents else { return Err(no_script()) };
                match scripts.iter().position(|other| other == script) {
                    Some(place) if !is_in => {
                        scripts.remove(place);
                        *index = place;
                    }
                    None if is_in => scripts.insert((*index).min(scripts.len()), *script),
                    _ => {}
                }
                (doc, vec![*script], is_in.then_some(*script))
            }
            Change::Goals { doc, goals } => {
                swap(&mut bank.containers.get_mut(doc).ok_or_else(no_container)?.goals.list, goals);
                (*doc, Vec::new(), None)
            }
            Change::Container { doc } => {
                let container = bank.containers.get(doc).ok_or_else(no_container)?;
                let (has_file, first) = (!container.is_new(), container.scripts().first().copied());
                match bank.listed.iter().position(|listed| listed == doc) {
                    Some(place) if !is_in => {
                        bank.listed.remove(place);
                        bank.deleted.extend(has_file.then_some(*doc));
                    }
                    None if is_in => {
                        bank.deleted.retain(|deleted| deleted != doc);
                        bank.list(*doc);
                    }
                    _ => {}
                }
                (*doc, Vec::new(), first.filter(|_| is_in))
            }
            Change::Override { doc } => {
                bank.containers.get_mut(doc).ok_or_else(no_container)?.is_reverting = !is_in;
                (*doc, Vec::new(), None)
            }
        };
        Ok(Changes { docs: vec![doc], ids: ChangedIds::These(ids), reveal: shown.and_then(reveal) })
    }
}

impl Action for ChangeFiles {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let changes = self.put(project, self.puts_in)?;
        Ok(Changes { reveal: changes.reveal.filter(|_| redo), ..changes })
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.put(project, !self.puts_in)
    }

    fn describe(&self) -> Description {
        Description::new(self.name.clone())
    }
}
