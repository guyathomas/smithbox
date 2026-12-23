//! Where links of other editors to talk scripts lead (`EsdReferenceHelper`).

use std::collections::HashMap;
use std::sync::{Arc, Weak};
use std::thread;

use ed_param::bank::ParamBanks;
use indexmap::IndexSet;
use parking_lot::Mutex;
use sb_contract::{DocId, Host, Project, Result, TaskContext};
use sb_core::app_host::crash::guarded;
use sb_core::reference_helpers::{Found, Link, Resolved, Resolver};
use sb_project::project_model::ProjectModel;

use super::{open, text, Container, Contents, EsdBank, EsdFile};
use crate::esd_core::ScriptKind;

const GIMMICKS: &str = "MapGimmickParam";

/// Opens containers that a link can lead into. Links are looked at under the lock of the project, where no file is read.
#[derive(Debug, Default)]
pub(super) struct Opener {
    host: Weak<Host>,
    /// Those to open next. `None` when no thread does that.
    waiting: Arc<Mutex<Option<IndexSet<DocId>>>>,
}

impl Opener {
    pub fn new(host: &Arc<Host>) -> Self {
        Self { host: Arc::downgrade(host), waiting: Arc::default() }
    }

    /// The page hears of it by the `doc-changed` that opening sends.
    fn open(&self, project: &Project, doc: DocId) {
        let mut waiting = self.waiting.lock();
        if let Some(waiting) = &mut *waiting {
            // Also the one that is being opened, as a save can take away what was just read
            waiting.insert(doc);
            return;
        }
        let Some(host) = self.host.upgrade() else { return };
        let (cx, queue) = (TaskContext::detached(&host, Some(project.id)), self.waiting.clone());
        let next = move || {
            let mut waiting = queue.lock();
            let doc = waiting.as_mut().and_then(IndexSet::pop);
            if doc.is_none() {
                *waiting = None;
            }
            doc
        };
        let run = move || {
            while let Some(doc) = next() {
                // Why it failed is in the log and in the list of files
                guarded(|| open(&cx, doc));
            }
        };
        if thread::Builder::new().spawn(run).is_ok() {
            *waiting = Some(IndexSet::from([doc]));
        }
    }
}

/// The first file of each number in the talk scripts that were read, as of a version of the project.
#[derive(Default)]
pub(super) struct TalkFiles(Mutex<Option<(u32, HashMap<i64, u32>)>>);

impl TalkFiles {
    fn find<'a>(&self, project: &Project, bank: &'a EsdBank, id: i64) -> Option<(&'a Container, &'a EsdFile)> {
        let (mut files, version) = (self.0.lock(), project.version());
        if files.as_ref().is_none_or(|(of, _)| *of != version) {
            let mut first = HashMap::new();
            for file in bank.containers().filter(is_talk).flat_map(|container| bank.files_of(container)) {
                if let Some(number) = talk_number(file) {
                    first.entry(number).or_insert(file.id);
                }
            }
            *files = Some((version, first));
        }
        let file = bank.file(*files.as_ref()?.1.get(&id)?)?;
        Some((bank.container(file.container).ok()?, file))
    }
}

pub(super) struct TalkResolver;

impl Resolver for TalkResolver {
    fn resolve(&self, project: &Project, link: &Link, id: i64) -> Option<Resolved> {
        let bank = project.parts.get::<EsdBank>().ok()?;
        match link {
            Link::TalkScript { map } => Some(talk(project, bank, map.as_deref(), id)),
            Link::MapGimmick => gimmick(project, bank, id),
            _ => None,
        }
    }

    fn search(&self, cx: &TaskContext, link: &Link, id: i32) -> Option<Result<Option<String>>> {
        match link {
            Link::TalkScript { map } => Some(search(cx, map.as_deref(), id.into())),
            _ => None,
        }
    }
}

/// Where the script of a character most likely is: in the talk scripts of its map, in those of the area, or in a file of
/// its own (Demon's Souls).
fn likely<'a>(bank: &'a EsdBank, map: Option<&str>, id: i64) -> Vec<&'a Container> {
    let area = map.filter(|map| map.chars().count() >= 3).map(|map| map.chars().take(3).collect::<String>());
    let area = area.map(|area| format!("{area}_00_00_00.talkesdbnd"));
    let names = [map.map(|map| format!("{map}.talkesdbnd")), area, Some(format!("t{id}"))];
    let mut found: Vec<&Container> = Vec::new();
    for container in names.iter().flatten().filter_map(|name| bank.find(name)) {
        if found.iter().all(|other| other.doc != container.doc) {
            found.push(container);
        }
    }
    found
}

fn is_talk(container: &&Container) -> bool {
    container.kind == ScriptKind::Talk
}

/// The number of `t<id>`, also with zeros before it.
fn talk_number(file: &EsdFile) -> Option<i64> {
    let digits = file.name.strip_prefix(['t', 'T'])?;
    digits.parse().ok().filter(|_| digits.bytes().all(|b| b.is_ascii_digit()))
}

fn talk_file<'a>(bank: &'a EsdBank, container: &'a Container, id: i64) -> Option<&'a EsdFile> {
    bank.files_of(container).find(|file| talk_number(file) == Some(id))
}

fn talk(project: &Project, bank: &EsdBank, map: Option<&str>, id: i64) -> Resolved {
    for container in likely(bank, map, id) {
        if matches!(container.contents, Contents::NotRead) {
            bank.opener.open(project, container.doc);
            return Resolved::Reading;
        }
        if let Some(file) = talk_file(bank, container, id) {
            return Resolved::Found(vec![found(project, container, Some(file))]);
        }
    }
    if let Some((container, file)) = bank.talk_files.find(project, bank, id) {
        return Resolved::Found(vec![found(project, container, Some(file))]);
    }
    match bank.containers().filter(is_talk).any(|container| matches!(container.contents, Contents::NotRead)) {
        true => Resolved::Unread,
        false => Resolved::Found(Vec::new()),
    }
}

/// The game builds the name of the talk scripts from the type of the gimmick: 1203 is `m02_12_03_00`.
fn gimmick(project: &Project, bank: &EsdBank, row: i64) -> Option<Resolved> {
    let doc = project.parts.get::<ParamBanks>().ok()?.primary.get(GIMMICKS)?;
    let param = doc.param();
    let Some(index) = i32::try_from(row).ok().and_then(|row| param.index_of_id(row)) else {
        return Some(Resolved::Broken(text(project, "ESD_Reference_No_Param_Row", &[&GIMMICKS, &row])));
    };
    let gimmick = param.value(index, param.column("gimmickType")?).ok()?.to_i32().ok()? % 10_000;
    let stem = format!("m02_{:02}_{:02}_00", gimmick / 100, gimmick % 100);
    let Some(container) = bank.find(&format!("{stem}.talkesdbnd")) else {
        return Some(Resolved::Broken(text(project, "ESD_Reference_Missing", &[&stem])));
    };
    if matches!(container.contents, Contents::NotRead) {
        bank.opener.open(project, container.doc);
    }
    // Which of several it is only the game knows
    let file = bank.files_of(container).next().filter(|_| container.files().len() == 1);
    Some(Resolved::Found(vec![found(project, container, file)]))
}

fn found(project: &Project, container: &Container, file: Option<&EsdFile>) -> Found {
    let aliases = project.parts.get::<ProjectModel>().ok().map(|model| &model.aliases);
    let stem = container.name.rsplit_once('.').filter(|_| container.is_binder);
    let name = stem.map_or(&*container.name, |(stem, _)| stem);
    let (name, alias) = match file.filter(|_| container.is_binder) {
        Some(file) => (format!("{name} / {}", file.name), aliases.and_then(|aliases| file.alias(aliases))),
        None => (name.to_owned(), aliases.and_then(|aliases| container.alias(aliases))),
    };
    let text = match alias.filter(|alias| !alias.is_empty()) {
        Some(alias) => format!("{name}: {alias}"),
        None => name,
    };
    Found { text, command: command(container, file), ..Found::default() }
}

fn command(container: &Container, file: Option<&EsdFile>) -> String {
    let file = file.filter(|_| container.is_binder).map_or("", |file| &file.name);
    format!("esd/select/{}/{file}", container.name)
}

/// Opens one after the other until the script is found.
fn search(cx: &TaskContext, map: Option<&str>, id: i64) -> Result<Option<String>> {
    let docs: Vec<_> = cx.read(|project| {
        let bank = project.parts.get::<EsdBank>()?;
        let others = bank.containers().filter(is_talk);
        Ok(likely(bank, map, id).into_iter().chain(others).map(|container| container.doc).collect())
    })?;
    for (index, doc) in docs.iter().enumerate() {
        cx.progress(index, docs.len())?;
        // One that can't be read says so in the list
        if open(cx, *doc).is_err() {
            continue;
        }
        let command = cx.read(|project| {
            let bank = project.parts.get::<EsdBank>()?;
            let container = bank.containers().find(|container| container.doc == *doc);
            Ok(container.and_then(|container| Some(command(container, Some(talk_file(bank, container, id)?)))))
        })?;
        if command.is_some() {
            return Ok(command);
        }
    }
    Ok(None)
}
