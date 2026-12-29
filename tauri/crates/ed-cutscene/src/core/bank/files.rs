//! Making, copying, renaming and deleting whole cutscenes. Every refusal is a localization key.

use std::mem::{replace, swap};
use std::sync::Arc;

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result, TaskContext};
use sb_edit::{wait_for_saves, DocKey, Edit, UnsavedRule};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_scripts::mqb::Mqb;

use super::action::history;
use super::cutscenes::no_cutscene;
use super::loading::{being_saved, Reading};
use super::{explained, open, text, Contents, Cutscene, CutsceneBank, Origin, EDITOR};
use crate::core::cuts::{add_cut, paste_cut, CutClip};
use crate::core::paths::{is_cutscene_name, replace_folder, replace_ignore_case};
use crate::core::Content;

const NO_CHANGE: &str = "CUTSCENE_File_No_Change";
const REVERTING: &str = "CUTSCENE_File_Pending_Revert";
const NAME_TAKEN: &str = "CUTSCENE_File_Name_Taken";
const FIRST_CUT: &str = "cut0010";

impl CutsceneBank {
    /// Why there can't be a cutscene of this name beside another one. `is_file` says whether the project or the game has a file.
    pub fn name_refusal(&self, beside: DocId, name: &str, is_file: impl Fn(&VfsPath) -> bool) -> Option<&'static str> {
        if !is_cutscene_name(name) {
            return Some("CUTSCENE_File_Name_Shape");
        }
        let is_free = |path: VfsPath| self.find(name).is_none() && !self.has_path(&path) && !is_file(&path);
        let path = self.cutscene(beside).and_then(|beside| beside.path_for(name));
        (!path.is_ok_and(is_free)).then_some(NAME_TAKEN)
    }

    /// Why a cutscene can't get this name. `CUTSCENE_File_No_Change` when it has it already.
    pub fn rename_refusal(&self, doc: DocId, name: &str, is_file: impl Fn(&VfsPath) -> bool) -> Option<&'static str> {
        match self.cutscene(doc) {
            Ok(cutscene) if cutscene.is_reverting => Some(REVERTING),
            Ok(cutscene) if cutscene.name == name => Some(NO_CHANGE),
            _ => self.name_refusal(doc, name, is_file),
        }
    }

    /// The next free name in the same map: `s10_00_0021` for `s10_00_0020`.
    pub fn suggest_name(&self, beside: DocId, is_file: impl Fn(&VfsPath) -> bool) -> Result<String> {
        let name = &self.cutscene(beside)?.name;
        let (start, first) = match is_cutscene_name(name) {
            true => (&name[..7], name[7..].parse().unwrap_or(0) + 1),
            false => ("s00_00_", 0),
        };
        let mut names = (first..first + 10000).map(|number: u32| format!("{start}{:04}", number % 10000));
        Ok(names.find(|name| self.name_refusal(beside, name, &is_file).is_none()).unwrap_or_else(|| name.clone()))
    }

    /// Why a cutscene can't be deleted. The game would still load one that only it has.
    pub fn delete_refusal(&self, doc: DocId) -> Option<&'static str> {
        match self.cutscene(doc) {
            Ok(cutscene) if cutscene.is_reverting => Some(REVERTING),
            Ok(cutscene) if cutscene.origin == Origin::Game => Some("CUTSCENE_File_Delete_Vanilla_Refused"),
            _ => None,
        }
    }
}

/// A change to the list.
enum Change {
    /// A cutscene of the list. One that has a file in the project and is out is deleted by the next save.
    Listed { doc: DocId },
    /// The project's file in place of the game's. The next save deletes it when it is out.
    Override { doc: DocId },
    /// `new` has the content of `old`, as `made`. If the game has a file under the old name that is shown again, and then
    /// `aside` is what `old` had in it.
    Rename { old: DocId, new: DocId, made: Arc<Content>, aside: Contents },
}

struct ChangeFiles {
    name: String,
    change: Change,
    /// Whether it puts something in or takes it out.
    puts_in: bool,
}

impl ChangeFiles {
    fn put(&mut self, project: &mut Project, is_in: bool) -> Result<Changes> {
        if project.is_saving() {
            // Whether a cutscene has a file is only known when the save is over
            return Err(being_saved());
        }
        let bank = project.parts.get_mut::<CutsceneBank>()?;
        let docs = match &mut self.change {
            Change::Listed { doc } => {
                if is_in {
                    bank.list(*doc)
                } else {
                    bank.unlist(*doc)
                }
                vec![*doc]
            }
            Change::Override { doc } => {
                bank.cutscenes.get_mut(doc).ok_or_else(no_cutscene)?.is_reverting = !is_in;
                vec![*doc]
            }
            Change::Rename { old, new, made, aside } => {
                let is_as_made = |doc: &DocId, made: Option<&Arc<Content>>| {
                    let content = bank.cutscenes.get(doc).and_then(Cutscene::content);
                    content.is_none() || content.zip(made).is_some_and(|(now, made)| now == made)
                };
                let is_shown_again = bank.cutscenes.get(old).ok_or_else(no_cutscene)?.in_game;
                let of_game = bank.cutscenes.get(old).and_then(|old| old.as_read.clone());
                let is_edited = !is_as_made(new, Some(made)) || is_shown_again && !is_as_made(old, of_game.as_ref());
                if !is_in && is_edited {
                    // It would be out of sight, and the next save would lose it
                    return Err(AppError::conflict("The cutscene was edited in another view since. Undo that first."));
                }
                if is_shown_again {
                    let old = bank.cutscenes.get_mut(old).ok_or_else(no_cutscene)?;
                    old.is_reverting = is_in && old.origin == Origin::Project;
                    if is_in {
                        *aside = replace(&mut old.contents, Contents::NotRead);
                    } else {
                        swap(&mut old.contents, aside);
                    }
                }
                match is_in {
                    true => bank.list(*new),
                    false => bank.unlist(*new),
                }
                if !is_shown_again {
                    match is_in {
                        true => bank.unlist(*old),
                        false => bank.list(*old),
                    }
                }
                vec![*new, *old]
            }
        };
        Ok(Changes { docs, ids: ChangedIds::These(Vec::new()), reveal: None })
    }
}

impl Action for ChangeFiles {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.put(project, self.puts_in)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.put(project, !self.puts_in)
    }

    fn describe(&self) -> Description {
        Description::new(self.name.clone())
    }
}

fn run(project: &mut Project, view: u32, name: &str, change: Change, puts_in: bool) -> Result<Changes> {
    let name = text(project, name, &[]);
    project.execute(history(view), Box::new(ChangeFiles { name, change, puts_in }))
}

/// The error for a refusal, with the name in it.
fn refuse(project: &Project, refusal: Option<&'static str>, name: &str) -> Result<()> {
    refusal.map_or(Ok(()), |key| Err(AppError::refused(text(project, key, &[&name]))))
}

/// Whether there is a file in the project or the game.
fn is_file(project: &Project) -> Result<impl Fn(&VfsPath) -> bool + '_> {
    let files = &project.parts.get::<ProjectModel>()?.files;
    Ok(|path: &VfsPath| files.fs().exists(path))
}

/// The binder that a cutscene is or will be made from.
fn binder_of(cx: &TaskContext, doc: DocId) -> Result<Arc<Vec<u8>>> {
    let (path, origin, reading) = cx.read(|project| {
        let cutscene = project.parts.get::<CutsceneBank>()?.cutscene(doc)?;
        Ok((cutscene.path.clone(), cutscene.origin.clone(), Reading::new(project)?))
    })?;
    let failed = |error| explained((reading.text)("CUTSCENE_File_Template_Failed", &[path.as_str()]), error);
    match origin {
        Origin::New(template) => Ok(template),
        _ => reading.data(&path).map(Arc::new).map_err(failed),
    }
}

/// Opens the document of a new cutscene beside another one. It isn't in the list yet.
fn make(project: &mut Project, beside: DocId, name: &str, binder: Arc<Vec<u8>>, content: Content) -> Result<DocId> {
    let bank = project.parts.get::<CutsceneBank>()?;
    // Again, because the list can have changed since. That no file has the path can't be looked up here
    refuse(project, bank.name_refusal(beside, name, |_| false), name)?;
    let path = bank.cutscene(beside)?.path_for(name)?;
    let key = DocKey::new(EDITOR, path.as_str());
    // An undone one that a redo could still bring back
    if let Some(old) = project.documents().find(&key) {
        project.close_doc(old)?;
        project.parts.get_mut::<CutsceneBank>()?.drop_cutscene(old);
    }
    let doc = project.open_doc(key, UnsavedRule::Differs)?;
    let cutscene = Cutscene {
        doc,
        path,
        name: name.to_owned(),
        origin: Origin::New(binder),
        in_game: false,
        is_reverting: false,
        contents: Contents::Read(Arc::new(content)),
        as_read: None,
        stored: None,
    };
    project.parts.get_mut::<CutsceneBank>()?.cutscenes.insert(doc, cutscene);
    Ok(doc)
}

/// A content like another without anything in it.
fn blank(like: &Content, name: &str, project: &Project) -> Content {
    let mqb = Mqb {
        name: name.to_owned(),
        resources: Vec::new(),
        cuts: Vec::new(),
        unused_timeline_slots: 0,
        ..like.to_mqb()
    };
    Content::new(mqb, &mut || project.new_id())
}

/// Adds a cutscene beside another one, with its version and frame rate. `fill` puts the first cut into it.
fn add(
    cx: &TaskContext,
    view: u32,
    beside: DocId,
    name: &str,
    history: &str,
    fill: impl FnOnce(&mut Content, &Project),
) -> Result<DocId> {
    wait_for_saves(cx)?;
    cx.read(|project| {
        let refusal = project.parts.get::<CutsceneBank>()?.name_refusal(beside, name, is_file(project)?);
        refuse(project, refusal, name)
    })?;
    open(cx, beside)?;
    let binder = binder_of(cx, beside)?;
    cx.edit(|project| {
        project.take_back()?;
        let mut content = blank(project.parts.get::<CutsceneBank>()?.content(beside)?, name, project);
        fill(&mut content, project);
        let doc = make(project, beside, name, binder, content)?;
        run(project, view, history, Change::Listed { doc }, true)?;
        Ok(doc)
    })
}

/// A new cutscene with an empty cut of five seconds. It is a file with the next save, as are the others here.
pub fn add_blank(cx: &TaskContext, view: u32, beside: DocId, name: &str) -> Result<DocId> {
    add(cx, view, beside, name, "CUTSCENE_File_New", |content, project| {
        add_cut(content, 0, FIRST_CUT, &mut || project.new_id());
    })
}

/// A new cutscene whose only cut is a [starter](crate::core::starter).
pub fn add_starter(cx: &TaskContext, view: u32, beside: DocId, name: &str, starter: &CutClip) -> Result<DocId> {
    add(cx, view, beside, name, "CUTSCENE_File_New_Starter", |content, project| {
        // Its resources are always new ones, as in a document that isn't the starter's
        paste_cut(content, (DocId(0), name), 0, FIRST_CUT, starter, &mut || project.new_id());
    })
}

/// A copy of a cutscene with its unsaved edits and camera keys.
pub fn paste(cx: &TaskContext, view: u32, source: DocId, name: &str) -> Result<DocId> {
    wait_for_saves(cx)?;
    cx.read(|project| {
        let refusal = project.parts.get::<CutsceneBank>()?.name_refusal(source, name, is_file(project)?);
        refuse(project, refusal, name)
    })?;
    open(cx, source)?;
    let binder = binder_of(cx, source)?;
    cx.edit(|project| {
        project.take_back()?;
        let bank = project.parts.get::<CutsceneBank>()?;
        let content = bank.content(source)?;
        let mut copy = Content {
            havok: content.havok.clone(),
            cameras: content.cameras.clone(),
            ..Content::new(content.to_mqb(), &mut || project.new_id())
        };
        retarget(&mut copy, &bank.cutscene(source)?.name, name);
        let doc = make(project, source, name, binder, copy)?;
        run(project, view, "CUTSCENE_File_Paste", Change::Listed { doc }, true)?;
        Ok(doc)
    })
}

/// Gives a cutscene another name. It becomes another document, whose id is the answer, or `None` when it has the name.
///
/// If the game has a cutscene under the old name, that is in the list again.
pub fn rename(cx: &TaskContext, view: u32, doc: DocId, name: &str) -> Result<Option<DocId>> {
    wait_for_saves(cx)?;
    let is_same = cx.read(|project| {
        let refusal = project.parts.get::<CutsceneBank>()?.rename_refusal(doc, name, is_file(project)?);
        if refusal == Some(NO_CHANGE) {
            return Ok(true);
        }
        refuse(project, refusal, name).map(|()| false)
    })?;
    if is_same {
        return Ok(None);
    }
    open(cx, doc)?;
    let binder = binder_of(cx, doc)?;
    cx.edit(|project| {
        project.take_back()?;
        let bank = project.parts.get::<CutsceneBank>()?;
        refuse(project, bank.rename_refusal(doc, name, |_| false), name)?;
        let mut content = Content::clone(bank.content(doc)?);
        retarget(&mut content, &bank.cutscene(doc)?.name, name);
        let new = make(project, doc, name, binder, content)?;
        let made = project.parts.get::<CutsceneBank>()?.cutscenes[&new].content().cloned().ok_or_else(no_cutscene)?;
        let change = Change::Rename { old: doc, new, made, aside: Contents::NotRead };
        run(project, view, "CUTSCENE_File_Rename", change, true)?;
        Ok(Some(new))
    })
}

/// Puts the name of the cutscene into its MQB and the paths of its resources.
fn retarget(content: &mut Content, old: &str, new: &str) {
    let header = Arc::make_mut(&mut content.header);
    header.name = replace_ignore_case(&header.name, old, new);
    for resource in &mut content.resources {
        let Some(path) = &resource.data.path else { continue };
        let renamed = replace_folder(path, old, new);
        if renamed != *path {
            Arc::make_mut(resource).data.path = Some(renamed);
        }
    }
}

/// Deletes a cutscene that the project has. If the game has it too, that one is used again. The project's file goes to the
/// backup folder with the next save, and an undo before that brings the cutscene back.
pub fn delete(cx: &TaskContext, view: u32, doc: DocId) -> Result<Changes> {
    wait_for_saves(cx)?;
    cx.edit(|project| {
        project.take_back()?;
        let bank = project.parts.get::<CutsceneBank>()?;
        let cutscene = bank.cutscene(doc)?;
        refuse(project, bank.delete_refusal(doc), &cutscene.name)?;
        let change = match cutscene.origin == Origin::Project && cutscene.in_game {
            true => Change::Override { doc },
            false => Change::Listed { doc },
        };
        run(project, view, "CUTSCENE_File_Delete", change, false)
    })
}
