//! The event files of a project, and what is in those that were read (`Data/EmevdBank.cs`, `Data/EmevdFileWrapper.cs`).

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_containers::DcxType;
use sb_contract::{AppError, DocId, Part, Project, ProjectType, Result, VanillaStatus};
use sb_edit::{Edit, IdBlocks};
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_scripts::emevd::{Emevd, EmevdCatalog, Event, Instruction, Parameter};

use super::comments::FileComments;
use super::compare::same_event;
use super::script::{Layouts, Script};

/// The event files of a project, with the layouts of its game's instructions.
#[derive(Debug)]
pub struct EmevdData {
    pub catalog: Arc<EmevdCatalog>,
    pub(super) game: ProjectType,
    pub(super) files: Vec<EventFile>,
    /// The file that each view shows, for the setting that saves it also without changes.
    pub(super) shown: HashMap<u32, u32>,
    /// What the blocks of ids belong to.
    owners: IdBlocks<Owner>,
}

impl Part for EmevdData {}

/// An event has the first id of its block, and lines that it got with it the others.
#[derive(Debug, Clone, Copy)]
struct Owner {
    file: u32,
    event: u32,
}

/// An event file. It is a document from when it is read on.
#[derive(Debug)]
pub struct EventFile {
    /// One of the project's ids.
    pub id: u32,
    /// `m10_00_00_00`
    pub name: String,
    /// `/event/m10_00_00_00.emevd.dcx`. In Dark Souls II that of the regulation, with the name of the file there.
    pub path: VfsPath,
    pub(super) source: Source,
    /// The project has its own copy.
    pub(super) in_project: bool,
    pub(super) content: Option<Content>,
    pub(super) problem: Option<AppError>,
    /// Held by whoever reads it.
    pub(super) reading: Arc<Mutex<()>>,
}

#[derive(Debug, Clone)]
pub(super) enum Source {
    /// A file, and the one beside it with the names of its events (DS1, DS1R, BB, DB_NT).
    Loose { names: Option<VfsPath> },
    /// Dark Souls II keeps them in the regulation.
    Regulation(InRegulation),
}

#[derive(Debug, Clone)]
pub(super) struct InRegulation {
    /// As it was when the editor was loaded, or as it was saved since.
    pub data: Arc<[u8]>,
    pub vanilla: GameCopy,
    pub member: RegulationMember,
}

/// C# takes the first of several entries with the same basename, including in the original DS2 regulation.
#[derive(Debug, Clone)]
pub(super) struct RegulationMember {
    pub path: String,
    pub id: i32,
    pub occurrences: usize,
}

/// The game's copy of a file.
#[derive(Debug, Clone)]
pub(super) enum GameCopy {
    Unreadable,
    Missing,
    Found(Arc<[u8]>),
}

impl InRegulation {
    /// C# compares it only when the editor is loaded. After a save the file counts as modified there.
    pub fn status(&self) -> VanillaStatus {
        match &self.vanilla {
            GameCopy::Unreadable => VanillaStatus::NoVanilla,
            GameCopy::Missing => VanillaStatus::Added,
            GameCopy::Found(vanilla) if *vanilla == self.data => VanillaStatus::Unchanged,
            GameCopy::Found(_) => VanillaStatus::Modified,
        }
    }
}

/// What is in a file that was read.
#[derive(Debug)]
pub struct Content {
    pub doc: DocId,
    /// The loose script or regulation member as read or last saved. For
    /// DS2 this shares the original allocation with InRegulation.
    pub(super) stored: Arc<[u8]>,
    pub(super) compression: DcxType,
    /// The file without its events.
    pub(super) head: Emevd,
    events: Vec<EventDoc>,
    /// Where events are, by their ids of the project. Those that an action has just put in or taken out may be missing or wrong.
    places: HashMap<u32, usize>,
    /// The first event with an ID, as the game finds it.
    by_id: HashMap<i64, usize>,
    pub(super) vanilla: Option<GameEvents>,
    /// Events and lines that an action took out, or that a new one brings. Kept until the file is closed, as an undo in any view
    /// can bring one back, or change it before.
    parked_events: HashMap<u32, EventDoc>,
    parked_lines: HashMap<u32, Instruction>,
    pub(super) comments: FileComments,
}

/// The game's events of a file, by ID. When several have the same one, they are in the order of the file.
pub(super) type GameEvents = HashMap<i64, Vec<Arc<Event>>>;

/// An event of a file.
#[derive(Debug, Clone)]
pub struct EventDoc {
    /// One of the project's ids. It stays when the event's ID changes.
    pub uid: u32,
    /// Shared with the game's when it is the same.
    pub(super) event: Arc<Event>,
    /// The ids of its instructions.
    pub(super) lines: Vec<u32>,
}

impl EventDoc {
    pub fn event(&self) -> &Event {
        &self.event
    }

    /// The ids of its lines. They stay the same when lines are moved.
    pub fn lines(&self) -> &[u32] {
        &self.lines
    }

    pub(super) fn instruction_mut(&mut self, line: u32) -> Option<&mut Instruction> {
        let index = self.lines.iter().position(|other| *other == line)?;
        Arc::make_mut(&mut self.event).instructions.get_mut(index)
    }
}

/// An event, or a line of one, with the file it is in.
#[derive(Debug, Clone, Copy)]
pub struct Place<'a> {
    pub file: &'a EventFile,
    pub content: &'a Content,
    pub event: &'a EventDoc,
    /// The index of the line.
    pub line: Option<usize>,
}

impl EmevdData {
    pub(super) fn new(catalog: Arc<EmevdCatalog>, game: ProjectType, files: Vec<EventFile>) -> Self {
        Self { catalog, game, files, shown: HashMap::new(), owners: IdBlocks::default() }
    }

    pub fn of(project: &Project) -> Result<&Self> {
        project.parts.get::<Self>()
    }

    /// `common` and `common_func`, then the others by name.
    pub fn files(&self) -> &[EventFile] {
        &self.files
    }

    pub fn file(&self, id: u32) -> Result<&EventFile> {
        self.files.iter().find(|file| file.id == id).ok_or_else(no_file)
    }

    pub(super) fn file_mut(&mut self, id: u32) -> Option<&mut EventFile> {
        self.files.iter_mut().find(|file| file.id == id)
    }

    /// Notes which file a view shows, or that it is closed.
    pub fn show(&mut self, view: u32, file: Option<u32>) {
        match file {
            Some(file) => drop(self.shown.insert(view, file)),
            None => drop(self.shown.remove(&view)),
        }
    }

    pub(super) fn shown_in(&self, view: u32) -> Option<u32> {
        self.shown.get(&view).copied()
    }

    /// In any case.
    pub fn file_named(&self, name: &str) -> Option<&EventFile> {
        let name = to_lower_invariant(name);
        self.files.iter().find(|file| to_lower_invariant(&file.name) == name)
    }

    /// The file and the event that an id belongs or belonged to.
    fn owner(&self, uid: u32) -> Option<Owner> {
        self.owners.get(uid).copied()
    }

    /// An event or a line, by its id. An error when it was deleted or its file is closed.
    pub fn find(&self, uid: u32) -> Result<Place<'_>> {
        let find = || {
            let owner = self.owner(uid)?;
            let file = self.file(owner.file).ok()?;
            let content = file.content.as_ref()?;
            let event = content.event(owner.event)?;
            let line = event.lines.iter().position(|line| *line == uid);
            (uid == event.uid || line.is_some()).then_some(Place { file, content, event, line })
        };
        find().ok_or_else(|| AppError::not_found("The event or line isn't there any more"))
    }

    /// As [`find`](Self::find), but not of a line.
    pub fn find_event(&self, uid: u32) -> Result<Place<'_>> {
        let place = self.find(uid)?;
        if place.line.is_some() {
            return Err(AppError::invalid("That is a line, not an event"));
        }
        Ok(place)
    }

    /// The files with the events that others start. They are read when the editor is loaded.
    pub(crate) fn shared_files(game: ProjectType) -> &'static [&'static str] {
        match game {
            ProjectType::DS2 | ProjectType::DS2S => &["SpEffectMustSub"],
            _ => &["common_func", "common"],
        }
    }

    /// Whether other files start its events.
    pub fn is_shared(&self, file: &EventFile) -> bool {
        let name = to_lower_invariant(&file.name);
        Self::shared_files(self.game).iter().any(|shared| to_lower_invariant(shared) == name)
    }

    /// The event that an Initialize Event in a file starts: its own, or else that of a shared file (`ResolveEvent`).
    pub fn resolve(&self, from: &EventFile, id: i64) -> Option<(&EventFile, &EventDoc)> {
        // The given one can be of another version of the data
        let own = from.with_id(id).and_then(|event| Some((self.file(from.id).ok()?, self.find(event.uid).ok()?.event)));
        own.or_else(|| {
            let shared = Self::shared_files(self.game).iter().filter_map(|name| self.file_named(name));
            shared.filter(|file| file.id != from.id).find_map(|file| Some((file, file.with_id(id)?)))
        })
    }

    /// An event worked out for reading.
    pub fn script<'a>(&'a self, content: &Content, event: &'a Event) -> Script<'a> {
        Script::new(self.layouts(content), event)
    }

    pub fn layouts(&self, content: &Content) -> Layouts<'_> {
        Layouts::new(&self.catalog, content.head.big_endian())
    }

    /// Notes whose ids these are.
    pub(super) fn own(&mut self, file: u32, event: u32, ids: std::ops::Range<u32>) {
        self.owners.insert(ids, Owner { file, event });
    }

    /// The file that an event or line belongs to.
    pub(super) fn find_file(&self, uid: u32) -> Option<u32> {
        Some(self.owner(uid)?.file)
    }

    /// The content of the file that an event or line belongs to, and its event. Also for one that was taken out.
    pub(super) fn owner_mut(&mut self, uid: u32) -> Option<(u32, &mut Content)> {
        let owner = self.owner(uid)?;
        Some((owner.event, self.file_mut(owner.file)?.content.as_mut()?))
    }
}

fn no_file() -> AppError {
    AppError::not_found("The event file isn't there any more")
}

impl EventFile {
    /// `None` until it is read.
    pub fn content(&self) -> Option<&Content> {
        self.content.as_ref()
    }

    /// Fails with the reason when it couldn't be read, or wasn't yet.
    pub fn read(&self) -> Result<&Content> {
        self.content.as_ref().ok_or_else(|| {
            let unread = || AppError::invalid(format!("{} isn't read yet", self.name));
            self.problem.clone().unwrap_or_else(unread)
        })
    }

    /// Why it couldn't be read the last time.
    pub fn problem(&self) -> Option<&AppError> {
        self.problem.as_ref()
    }

    pub fn doc(&self) -> Option<DocId> {
        self.content.as_ref().map(|content| content.doc)
    }

    /// A saved event can still have a comment file waiting for a retry.
    pub(crate) fn is_unsaved(&self, project: &Project) -> bool {
        self.content().is_some_and(|content| project.documents().is_unsaved(content.doc) || content.pending_comments())
    }

    pub fn in_project(&self) -> bool {
        self.in_project
    }

    /// `common`, `common_func` and their like.
    pub fn is_common(&self) -> bool {
        to_lower_invariant(&self.name).starts_with("common")
    }

    /// The first event with an ID.
    pub fn with_id(&self, id: i64) -> Option<&EventDoc> {
        self.content.as_ref()?.with_id(id)
    }

    /// How the saved file compares with the game's. `None` for as long as that isn't known.
    pub fn status(&self, files: &ProjectFiles) -> VanillaStatus {
        match &self.source {
            Source::Loose { .. } => files.status(&self.path),
            Source::Regulation(entry) => entry.status(),
        }
    }
}

impl Content {
    pub(super) fn new(doc: DocId, stored: Arc<[u8]>, compression: DcxType, head: Emevd, events: Vec<EventDoc>) -> Self {
        let mut content = Self {
            doc,
            stored,
            compression,
            head,
            events,
            places: HashMap::new(),
            by_id: HashMap::new(),
            vanilla: None,
            parked_events: HashMap::new(),
            parked_lines: HashMap::new(),
            comments: FileComments::default(),
        };
        content.reindex();
        content
    }

    /// In the order of the file.
    pub fn events(&self) -> &[EventDoc] {
        &self.events
    }

    /// The format, the linked files and the strings, without the events.
    pub fn head(&self) -> &Emevd {
        &self.head
    }

    /// The first event with an ID, as the game finds it.
    pub fn with_id(&self, id: i64) -> Option<&EventDoc> {
        self.events.get(*self.by_id.get(&id)?)
    }

    fn event(&self, uid: u32) -> Option<&EventDoc> {
        self.events.get(self.place(uid)?)
    }

    pub(super) fn place(&self, uid: u32) -> Option<usize> {
        let is_there = |index: &usize| self.events.get(*index).is_some_and(|event| event.uid == uid);
        let known = self.places.get(&uid).copied().filter(is_there);
        known.or_else(|| self.events.iter().position(|event| event.uid == uid))
    }

    /// To be called after a change of the list or of an ID.
    pub(super) fn reindex(&mut self) {
        self.places = self.events.iter().enumerate().map(|(index, event)| (event.uid, index)).collect();
        self.by_id.clear();
        for (index, event) in self.events.iter().enumerate() {
            if let Entry::Vacant(first) = self.by_id.entry(event.event.id) {
                first.insert(index);
            }
        }
    }

    /// How each event is compared with the game's, also with unsaved edits (`EventStatus`). Events with the same ID are compared
    /// in pairs, where C# compares all with the first one of the game.
    pub fn statuses(&self) -> Vec<VanillaStatus> {
        let mut counts: HashMap<i64, usize> = HashMap::new();
        let status = |event: &EventDoc| {
            let count = counts.entry(event.event.id).or_default();
            *count += 1;
            self.status_of(event, *count - 1)
        };
        self.events.iter().map(status).collect()
    }

    pub fn status(&self, event: &EventDoc) -> VanillaStatus {
        self.status_of(event, self.count_before(event))
    }

    /// The game's event that this one is compared with.
    pub fn vanilla_of(&self, event: &EventDoc) -> Option<&Event> {
        let events = self.vanilla.as_ref()?.get(&event.event.id)?;
        events.get(self.count_before(event)).map(Arc::as_ref)
    }

    fn count_before(&self, event: &EventDoc) -> usize {
        let before = self.events.iter().take_while(|other| other.uid != event.uid);
        before.filter(|other| other.event.id == event.event.id).count()
    }

    fn status_of(&self, event: &EventDoc, count: usize) -> VanillaStatus {
        let Some(vanilla) = &self.vanilla else { return VanillaStatus::NoVanilla };
        match vanilla.get(&event.event.id).and_then(|events| events.get(count)) {
            None => VanillaStatus::Added,
            Some(vanilla) if Arc::ptr_eq(vanilla, &event.event) || same_event(vanilla, &event.event) => {
                VanillaStatus::Unchanged
            }
            Some(_) => VanillaStatus::Modified,
        }
    }

    /// An event to change, also one that was taken out. Only actions do that.
    pub(super) fn event_mut(&mut self, uid: u32) -> Option<&mut EventDoc> {
        match self.place(uid) {
            Some(index) => self.events.get_mut(index),
            None => self.parked_events.get_mut(&uid),
        }
    }

    /// The instruction of a line to change, also of one that was taken out.
    pub(super) fn instruction_mut(&mut self, event: u32, line: u32) -> Option<&mut Instruction> {
        if self.parked_lines.contains_key(&line) {
            return self.parked_lines.get_mut(&line);
        }
        self.event_mut(event)?.instruction_mut(line)
    }

    pub(super) fn park_event(&mut self, event: EventDoc) {
        self.parked_events.insert(event.uid, event);
    }

    pub(super) fn park_line(&mut self, line: u32, instruction: Instruction) {
        self.parked_lines.insert(line, instruction);
    }

    /// Puts an event back that was taken out. False when there is none.
    pub(super) fn insert_event(&mut self, uid: u32, at: usize) -> bool {
        let Some(event) = self.parked_events.remove(&uid) else { return false };
        self.events.insert(at.min(self.events.len()), event);
        true
    }

    /// Takes an event out. The answer is where it was.
    pub(super) fn remove_event(&mut self, uid: u32) -> Option<usize> {
        let index = self.place(uid)?;
        let event = self.events.remove(index);
        self.park_event(event);
        Some(index)
    }

    /// Makes these the events of the file, in this order. The answer is what they were before.
    pub(super) fn set_events(&mut self, uids: &[u32]) -> Vec<u32> {
        let old: Vec<u32> = self.events.iter().map(|event| event.uid).collect();
        self.parked_events.extend(self.events.drain(..).map(|event| (event.uid, event)));
        self.events = uids.iter().filter_map(|uid| self.parked_events.remove(uid)).collect();
        old
    }

    /// Makes these the lines of an event, in this order, with the parameters that go with them. Lines that it has no more are kept
    /// for an undo. The answer is what it had before, or `None`, with nothing changed, when a line is neither there nor kept.
    pub(super) fn set_lines(&mut self, event: u32, lines: &[u32], parameters: &[Parameter]) -> Option<OldLines> {
        let place = self.place(event);
        let Self { events, parked_events, parked_lines, .. } = self;
        let doc = match place {
            Some(index) => events.get_mut(index),
            None => parked_events.get_mut(&event),
        }?;
        let mut wanted = HashSet::with_capacity(lines.len());
        let here: HashSet<u32> = doc.lines.iter().copied().collect();
        if !lines.iter().all(|line| wanted.insert(*line) && (here.contains(line) || parked_lines.contains_key(line))) {
            return None;
        }
        let event = Arc::make_mut(&mut doc.event);
        parked_lines.extend(doc.lines.iter().copied().zip(event.instructions.drain(..)));
        event.instructions = lines.iter().filter_map(|line| parked_lines.remove(line)).collect();
        let parameters = std::mem::replace(&mut event.parameters, parameters.to_vec());
        Some(OldLines { lines: std::mem::replace(&mut doc.lines, lines.to_vec()), parameters })
    }
}

/// What an event had before [`Content::set_lines`].
pub(super) struct OldLines {
    pub lines: Vec<u32>,
    pub parameters: Vec<Parameter>,
}
