//! Opening a character with its work, links to one, and the editor as the host knows it.

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::event::ViewChange;
use sb_contract::{
    AppError, Availability, Descriptor, Editor, Project, Result, SaveReport, SaveScope, TaskContext, UnsavedFile,
};
use sb_edit::{wait_for_saves, DocKey, Edit, UnsavedRule};
use sb_project::project_model::{self, ProjectModel};
use sb_resources::animation_data::ModelKind;
use sb_settings::settings::json;

use super::character::{container_of, kind_of, AnimationCharacter, ClipSource, Source};
use super::{emit, AnimationBank, OpenCharacter, Version, EDITOR};
use crate::checks::{behavior_clips, GravityCheck, TimeActs};
use crate::names::animation_id;
use crate::work::{read_base, read_keys, Manifest, ManifestClip, WorkFolder};

/// What to open.
#[derive(Debug, Clone)]
pub struct Open {
    pub name: String,
    /// `None` to find out by the name.
    pub kind: Option<ModelKind>,
    /// Drops what is unsaved in the open character.
    pub discard: bool,
    /// The name of the clip to select.
    pub clip: Option<String>,
}

/// What a link asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub name: String,
    pub clip: Option<String>,
}

/// All that is read of a character.
struct Read {
    character: Arc<AnimationCharacter>,
    clips: Vec<Arc<ClipSource>>,
    work: Work,
    time_acts: Arc<TimeActs>,
    gravity: GravityCheck,
}

/// The work files, matched to the clips.
#[derive(Default)]
struct Work {
    stored: IndexMap<u32, Version>,
    exported: Vec<u32>,
    deleted: Vec<Arc<ClipSource>>,
    unreadable: Vec<ManifestClip>,
}

/// Opens a character, object or asset in place of the one that is open. `Conflict` when that has unsaved work. After an error
/// it stays open.
pub fn open(cx: &TaskContext, what: &Open) -> Result<()> {
    open_while(cx, what, |_| Ok(()))
}

/// Read outside the project lock, then verify the initiating request and
/// selection again before replacing the current character or its history.
pub fn open_while(cx: &TaskContext, what: &Open, check: impl Fn(&Project) -> Result<()>) -> Result<()> {
    loop {
        wait_for_saves(cx)?;
        let (source, ids, revision) = cx.read(|project| {
            check(project)?;
            let bank = project.parts.get::<AnimationBank>()?;
            check_unsaved(project, what)?;
            let source = Source::of(project)?;
            // The same clips keep their ids
            let is_same = |open: &&OpenCharacter| open.character.name.eq_ignore_ascii_case(&what.name);
            let known = bank.open.iter().filter(is_same).flat_map(|open| open.clips.iter().chain(&open.deleted));
            let known: HashMap<_, _> = known.map(|clip| (clip.name.clone(), clip.id)).collect();
            Ok((source, known, bank.revision()))
        })?;
        cx.message(what.name.clone());
        // Ids are taken one by one. Few characters have more than 10,000 clips
        let mut fresh = std::iter::from_fn(|| cx.read(|project| Ok(project.ids(256))).ok()).flatten();
        let mut id = |name: &str| ids.get(name).copied().or_else(|| fresh.next()).unwrap_or_default();
        let read = read(cx, &source, what, &mut id);

        let is_open = cx.edit(|project| {
            check(project)?;
            // A save or character scale may have changed files during the read.
            if project.is_saving() || project.parts.get::<AnimationBank>()?.revision() != revision {
                return Ok(false);
            }
            check_unsaved(project, what)?;
            show(project, what, read?)?;
            Ok(true)
        })?;
        if is_open {
            return Ok(());
        }
    }
}

fn check_unsaved(project: &Project, what: &Open) -> Result<()> {
    let bank = project.parts.get::<AnimationBank>()?;
    if !what.discard && bank.open.as_ref().is_some_and(|open| project.documents().is_unsaved(open.doc)) {
        return Err(AppError::conflict("The open character has unsaved work"));
    }
    Ok(())
}

fn read(cx: &TaskContext, source: &Source, what: &Open, id: &mut dyn FnMut(&str) -> u32) -> Result<Read> {
    let (character, time_acts) = read_files(cx, source, what)?;
    let mut clips = character.clips(&mut *id);
    let work = read_work(source, &character, &mut clips, id)?;
    Ok(Read {
        character: Arc::new(character),
        clips,
        work,
        time_acts: Arc::new(time_acts),
        gravity: GravityCheck::of(source.format.game, &source.format.words),
    })
}

/// The character as stored in game and project files. Reading it leaves the
/// editor's open character, work files, selection, and history alone.
pub struct Inspection {
    pub character: AnimationCharacter,
    pub clips: Vec<Arc<ClipSource>>,
    pub time_acts: TimeActs,
}

impl Inspection {
    pub fn clip(&self, source: &ClipSource) -> Option<Arc<sb_resources::animation_data::Clip>> {
        match source.origin {
            super::character::Origin::File(index) => self.character.package.clip(index),
            _ => None,
        }
    }
}

pub fn inspect(cx: &TaskContext, name: &str) -> Result<Inspection> {
    let what = Open { name: name.to_owned(), kind: Some(ModelKind::Character), discard: false, clip: None };
    loop {
        wait_for_saves(cx)?;
        let (source, revision) = cx.read(|p| Ok((Source::of(p)?, p.parts.get::<AnimationBank>()?.revision())))?;
        let read = read_files(cx, &source, &what);
        // A character can span many binders. Discard a partial read if an
        // export replaced any of them while the loop was running.
        if cx.read(|p| Ok(p.is_saving() || p.parts.get::<AnimationBank>()?.revision() != revision))? {
            continue;
        }
        let (character, time_acts) = read?;
        let clips = character.clips_alone();
        return Ok(Inspection { character, clips, time_acts });
    }
}

fn read_files(cx: &TaskContext, source: &Source, what: &Open) -> Result<(AnimationCharacter, TimeActs)> {
    let Source { format, files, locator } = source;
    let (words, fs, name) = (&format.words, files.fs(), what.name.as_str());
    let kind = what.kind.unwrap_or_else(|| kind_of(locator, name));
    let container = container_of(locator, name, kind);
    if kind == ModelKind::Asset && container.is_none() {
        return Err(AppError::not_found(words.format("ANIM_Open_No_Container", &[&name])));
    }
    let character = AnimationCharacter::read(fs, format, name, kind, container).map_err(|error| {
        let message = words.format("ANIM_Open_Failed", &[&name]);
        AppError { message, ..error.clone().with_details(error.to_string()) }
    })?;
    let mut character =
        character.ok_or_else(|| AppError::unsupported(words.format("ANIM_Open_No_Animations", &[&name])))?;
    cx.check()?;

    let time_acts = TimeActs::read(format.game, character.package.binders(), &format.options, words);
    cx.check()?;
    if kind == ModelKind::Character {
        let names = [name, character.set.as_str()];
        character.behavior_clips = behavior_clips(fs, locator, &format.options, words, &names);
    }
    cx.check()?;
    Ok((character, time_acts))
}

/// Reads the work files. Deleted clips are taken out of the list, and new ones that weren't exported are put in.
fn read_work(
    source: &Source,
    character: &AnimationCharacter,
    clips: &mut Vec<Arc<ClipSource>>,
    id: &mut dyn FnMut(&str) -> u32,
) -> Result<Work> {
    let words = &source.format.words;
    let folder = WorkFolder::new(&character.set)?;
    // Not of the game: its files are only read where the project has none
    let files = source.files.project();
    let path = folder.manifest()?;
    let read = || match files.try_read(&path)? {
        Some(data) => Manifest::read(&json::decode(&data)),
        None => Ok(None),
    };
    // With a damaged one a save would drop all that it has, so the character isn't opened. C# opens it without the work
    let manifest = read().map_err(|error| {
        let message = words.format("ANIM_Work_Load_Failed", &[&path.as_str()]);
        AppError { message, ..error.clone().with_details(error.to_string()) }
    })?;
    let Some(manifest) = manifest else { return Ok(Work::default()) };

    let mut work = Work::default();
    let find =
        |clips: &[Arc<ClipSource>], name: &str| clips.iter().position(|clip| clip.name.eq_ignore_ascii_case(name));
    for name in &manifest.deleted {
        // It isn't there any more once that is exported
        if let Some(at) = find(clips, name) {
            work.deleted.push(clips.remove(at));
        }
    }
    let read_clip = |entry: &ManifestClip| -> Result<_> {
        let base = files.read(&folder.base(&entry.name)?)?;
        let mut clip = read_base(&base, character.skeleton())?;
        if let Some(keys) = files.try_read(&folder.keys(&entry.name)?)? {
            let missing = |bone: &str| {
                let message = words.format("ANIM_Work_Bone_Missing", &[&bone, &entry.name.as_str()]);
                tracing::error!(priority = "high", "{message}");
            };
            clip = read_keys(&clip, &json::decode(&keys), character.skeleton(), missing)?;
        }
        let import = entry.import.as_ref().and_then(|import| import.source()).map(Arc::new);
        Ok(clip.edited(|clip| clip.imported_from = import))
    };
    for entry in manifest.clips {
        let clip = match read_clip(&entry) {
            Ok(clip) => Arc::new(clip),
            Err(error) => {
                let folder = folder.path().as_str();
                let message = words.format("ANIM_Work_Clip_Load_Failed", &[&entry.name.as_str(), &folder]);
                tracing::error!(priority = "high", details = %error, "{message}");
                work.unreadable.push(entry);
                continue;
            }
        };
        let source = match find(clips, &entry.name) {
            Some(at) => clips[at].clone(),
            // It was never exported
            None => {
                let name = entry.template.as_deref().unwrap_or_default();
                let template = find(clips, name).map(|at| &clips[at]);
                let template = template.or_else(|| find(&work.deleted, name).map(|at| &work.deleted[at]));
                let animation = animation_id(source.format.game, &entry.name);
                let Some((template, animation)) = template.zip(animation) else {
                    let name = if name.is_empty() { "-" } else { name };
                    let message = words.format("ANIM_Work_Template_Missing", &[&entry.name.as_str(), &name]);
                    tracing::error!(priority = "high", "{message}");
                    work.unreadable.push(entry);
                    continue;
                };
                let mut made = ClipSource::made_from(template, id(&entry.name), source.format.game, animation);
                // The files have the name that they were saved with
                made.name.clone_from(&entry.name);
                let made = Arc::new(made);
                clips.push(made.clone());
                made
            }
        };
        if entry.exported && !source.is_new() {
            work.exported.push(source.id);
        }
        work.stored.insert(source.id, Version { source, clip });
    }
    clips.sort_by_key(|clip| clip.animation_id);
    Ok(work)
}

/// Makes it the open one.
fn show(project: &mut Project, what: &Open, read: Read) -> Result<()> {
    let bank = project.parts.get::<AnimationBank>()?;
    // Opened again, it keeps its selection
    let is_same = |open: &&OpenCharacter| open.character.name.eq_ignore_ascii_case(&what.name);
    let selected = bank.open.as_ref().filter(is_same).and_then(OpenCharacter::selected).map(|clip| clip.name.clone());
    close(project)?;

    let Read { character, clips, work, time_acts, gravity } = read;
    let doc = project.open_doc(DocKey::new(EDITOR, character.set.as_str()), UnsavedRule::Differs)?;
    let exported = work.exported.iter().map(|id| (*id, work.stored[id].clip.clone())).collect();
    let mut open = OpenCharacter {
        doc,
        character,
        clips,
        selected: None,
        edited: work.stored.clone(),
        stored: work.stored,
        exported,
        deleted: work.deleted,
        unreadable: work.unreadable,
        is_half_saved: Arc::default(),
        time_acts,
        gravity,
    };
    let wanted = what.clip.as_deref();
    let found = wanted.and_then(|clip| find_wanted(&open, clip));
    if let (Some(clip), None) = (wanted, &found) {
        log_missing(&open, clip);
    }
    open.selected = found.or_else(|| Some(open.find(selected.as_deref()?)?.id));
    let bank = project.parts.get_mut::<AnimationBank>()?;
    bank.open = Some(open);
    // Another one may have been chosen meanwhile
    bank.wanted.take_if(|wanted| wanted.name.eq_ignore_ascii_case(&what.name));
    emit(project, ViewChange::Active);
    Ok(())
}

/// Closes the open character with what is unsaved in it.
pub(super) fn close(project: &mut Project) -> Result<()> {
    if let Ok(open) = super::opened(project) {
        let doc = open.doc;
        project.close_doc(doc)?;
        project.parts.get_mut::<AnimationBank>()?.open = None;
    }
    Ok(())
}

/// A clip by its name or its animation ID, as links have it.
fn find_wanted(open: &OpenCharacter, clip: &str) -> Option<u32> {
    let id = clip.trim().parse().ok().or_else(|| animation_id(open.character.format.game, clip));
    let found = open.find(clip).or_else(|| open.clips.iter().find(|source| Some(source.animation_id) == id));
    found.map(|source| source.id)
}

fn log_missing(open: &OpenCharacter, clip: &str) {
    let message = open.character.format.words.format("ANIM_Open_Clip_Missing", &[&clip, &open.character.name.as_str()]);
    tracing::error!(priority = "high", "{message}");
}

/// Follows a link, which is what comes after `animation/`: `open/<character>` or `open/<character>/<clip>`. The clip of the open
/// character is selected. Another character is only noted, in [`AnimationBank::wanted`], for the page to open: that takes a
/// while, and the user may have to be asked about unsaved work.
pub fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
    let (name, clip) = match command {
        ["open", name] => (*name, None),
        ["open", name, clip, ..] => (*name, Some(*clip).filter(|clip| !clip.is_empty())),
        _ => return Err(AppError::unsupported(format!("There is no \"animation/{}\"", command.join("/")))),
    };
    let bank = project.parts.get_mut::<AnimationBank>()?;
    if let Some(open) = bank.open.as_ref().filter(|open| open.character.name.eq_ignore_ascii_case(name)) {
        let Some(clip) = clip else { return Ok(()) };
        return match find_wanted(open, clip) {
            Some(clip) => super::select_clip(project, Some(clip)),
            None => {
                log_missing(open, clip);
                Ok(())
            }
        };
    }
    bank.wanted = Some(Wanted { name: name.to_owned(), clip: clip.map(str::to_owned) });
    emit(project, ViewChange::Active);
    Ok(())
}

/// The Animation Editor.
pub struct AnimationEditor;

impl Editor for AnimationEditor {
    fn id(&self) -> &'static str {
        EDITOR
    }

    fn available(&self, descriptor: &Descriptor) -> Availability {
        project_model::available(EDITOR, descriptor)
    }

    /// No character is open then. A second call closes the one that is.
    fn load(&self, cx: &TaskContext) -> Result<()> {
        loop {
            wait_for_saves(cx)?;
            let is_loaded = cx.edit(|project| {
                if project.is_saving() {
                    return Ok(false);
                }
                project.parts.get::<ProjectModel>()?;
                self.unload(project);
                project.parts.insert(AnimationBank::default());
                AnimationBank::sources_changed(project);
                emit(project, ViewChange::Active);
                Ok(true)
            })?;
            if is_loaded {
                return cx.progress(1, 1);
            }
        }
    }

    fn unload(&self, project: &mut Project) {
        if let Err(error) = close(project) {
            tracing::error!("The character wasn't closed: {error}");
        }
        project.parts.remove::<AnimationBank>();
    }

    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let Ok(open) = super::opened(project) else { return Vec::new() };
        if !project.documents().is_unsaved(open.doc) {
            return Vec::new();
        }
        let name = WorkFolder::new(&open.character.set);
        let name = name.map_or_else(|_| open.character.set.clone(), |folder| folder.path().as_str().to_owned());
        vec![UnsavedFile { editor: EDITOR.to_owned(), name, doc: Some(open.doc) }]
    }

    /// Writes the work files. The anibnds are only written by [`export`](super::export).
    fn save(&self, cx: &TaskContext, _: SaveScope) -> Result<SaveReport> {
        sb_edit::save(cx, |project| super::saving::pending_files(project, false))
    }

    fn mark_unsaved(&self, project: &mut Project) {
        if let Ok(open) = super::opened(project) {
            let doc = open.doc;
            project.mark_unsaved(doc);
        }
    }

    fn reveal(&self, project: &mut Project, _: u32, objects: &[u32]) {
        for clip in objects {
            if super::select_clip(project, Some(*clip)).is_ok() {
                return;
            }
        }
    }

    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        navigate(project, command)
    }
}
