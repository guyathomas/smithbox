//! The events of the time acts in a character's anibnds, only to look at: edits that the Time Act Editor hasn't saved aren't in
//! them.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use sb_containers::ReadOptions;
use sb_contract::{AppError, ProjectType, Result};
use sb_io::SoulsFile;
use sb_project::vfs::VfsPath;
use sb_resources::animation_data::GameBinder;
use sb_scripts::tae::{AnimMiniHeader, Event, Tae};
use sb_settings::{Assets, Localization};

use crate::names::category_size;

/// A file with this ID says that the time acts have higher ones.
const VERSION_MARKER: i32 = 9_999_999;
/// How many imports of imports are followed.
const LONGEST_CHAIN: usize = 8;

/// An event of an animation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeActEvent {
    pub event_type: i32,
    /// In seconds.
    pub start: f32,
    pub end: f32,
    /// It has no end, and `end` is what is shown for it.
    pub is_open_ended: bool,
    /// The first four bytes of its parameters, if it has as many.
    pub first_field: Option<i32>,
}

/// The events of each animation, by its ID.
#[derive(Debug, Default)]
pub struct TimeActs {
    events: HashMap<i64, Arc<[TimeActEvent]>>,
    imports: HashMap<i64, i64>,
    /// Animations whose file another entry plays, which may have no entry of their own.
    played: HashSet<i64>,
    names: HashMap<i32, String>,
}

impl TimeActs {
    /// Reads them all. Of several entries for an animation the first one counts. One that imports another animation's events has
    /// these. Files that can't be read are in the log.
    pub fn read<'a>(
        game: ProjectType,
        binders: impl IntoIterator<Item = (&'a VfsPath, &'a GameBinder)>,
        options: &ReadOptions,
        words: &Localization,
    ) -> Self {
        let mut acts = Self { names: event_names(game, words), ..Self::default() };
        let mut imports: Vec<(i64, i64)> = Vec::new();
        for (path, binder) in binders {
            let has_marker = binder.files().iter().any(|file| file.id == VERSION_MARKER);
            let first = if has_marker && game != ProjectType::DES { 5_000_000 } else { 3_000_000 };
            for file in binder.files() {
                let name = file.name.as_deref().unwrap_or_default();
                if !name.to_ascii_lowercase().ends_with(".tae") {
                    continue;
                }
                let read = || -> sb_io::Result<Option<Tae>> {
                    let data = binder.read_file(file)?;
                    // Categories without a time act have an empty file
                    if data.len() < 4 {
                        return Ok(None);
                    }
                    let (data, _) = sb_containers::unwrap_dcx(&data, options)?;
                    Tae::from_bytes(&data).map(Some)
                };
                match read() {
                    Ok(Some(tae)) => acts.add(&tae, i64::from(file.id % first), category_size(game), &mut imports),
                    Ok(None) => {}
                    Err(error) => {
                        let message = words.format("ANIM_Gravity_Read_Failed", &[&path.as_str()]);
                        tracing::error!(priority = "high", details = %format!("{name}: {error}"), "{message}");
                    }
                }
            }
        }
        acts.resolve(&imports);
        acts
    }

    fn add(&mut self, tae: &Tae, category: i64, size: i64, imports: &mut Vec<(i64, i64)>) {
        let full = |id: i64| if id >= size { id } else { category * size + id };
        for animation in &tae.animations {
            let id = full(animation.id);
            match &animation.mini_header {
                AnimMiniHeader::ImportOtherAnim { import_from_anim_id, .. } => {
                    imports.push((id, full((*import_from_anim_id).into())));
                    continue;
                }
                AnimMiniHeader::Standard(header) if header.imports_hkx => {
                    self.played.insert(full(header.import_hkx_source_anim_id.into()));
                }
                AnimMiniHeader::Standard(_) => {}
            }
            self.events.entry(id).or_insert_with(|| animation.events.iter().map(TimeActEvent::of).collect());
        }
    }

    fn resolve(&mut self, imports: &[(i64, i64)]) {
        let mut sources = HashMap::new();
        for (id, from) in imports {
            sources.entry(*id).or_insert(*from);
        }
        for (id, _) in imports {
            let mut source = sources[id];
            for _ in 0..LONGEST_CHAIN {
                let Some(next) = sources.get(&source) else { break };
                source = *next;
            }
            if self.events.contains_key(id) {
                continue;
            }
            if let Some(events) = self.events.get(&source).cloned() {
                self.events.insert(*id, events);
                self.imports.insert(*id, source);
            }
        }
    }

    /// None could be read, or there are none.
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Whether an animation has an entry, or another entry plays its file.
    pub fn uses(&self, animation: i64) -> bool {
        self.events.contains_key(&animation) || self.played.contains(&animation)
    }

    /// `None` without an entry.
    pub fn events(&self, animation: i64) -> Option<&[TimeActEvent]> {
        self.events.get(&animation).map(|events| &**events)
    }

    /// The animation that an entry has its events from.
    pub fn imported_from(&self, animation: i64) -> Option<i64> {
        self.imports.get(&animation).copied()
    }

    /// The name of a type of event, for games whose events are known.
    pub fn event_name(&self, event_type: i32) -> Option<&str> {
        self.names.get(&event_type).map(String::as_str)
    }
}

impl TimeActEvent {
    fn of(event: &Event) -> Self {
        Self {
            event_type: event.event_type,
            start: event.start_time,
            end: event.end_time,
            is_open_ended: event.is_infinite_end(),
            first_field: event.parameter_bytes.first_chunk().map(|bytes| i32::from_le_bytes(*bytes)),
        }
    }
}

/// The folder with what is known of a game's events. The remaster has those of Dark Souls.
pub(super) fn definitions(game: ProjectType) -> PathBuf {
    let game = match game {
        ProjectType::DS1R => ProjectType::DS1,
        ProjectType::DB_NT => ProjectType::DB,
        game => game,
    };
    Assets::path("TAE").join(game.folder())
}

/// Reads the types of events of characters. `None` when nothing is known of the game's.
pub(super) fn read_types<T>(
    game: ProjectType,
    words: &Localization,
    read: impl FnOnce(roxmltree::Node) -> Result<T>,
) -> Option<T> {
    let path = definitions(game).join("Defs/Character.xml");
    let result = match std::fs::read_to_string(path) {
        Ok(text) => {
            let document = roxmltree::Document::parse(text.trim_start_matches('\u{feff}'));
            document.map_err(|error| AppError::internal(error.to_string())).and_then(|xml| read(xml.root_element()))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => Err(error.into()),
    };
    result
        .inspect_err(|error| {
            let message = words.get("ANIM_Gravity_Template_Failed");
            tracing::error!(priority = "high", details = %error, "{message}");
        })
        .ok()
}

fn event_names(game: ProjectType, words: &Localization) -> HashMap<i32, String> {
    let read = |root: roxmltree::Node| {
        let mut names = HashMap::new();
        for action in root.children().filter(|node| node.has_tag_name("action")) {
            let id = action.attribute("id").and_then(|id| id.trim().parse().ok());
            if let (Some(id), Some(name)) = (id, action.attribute("name").filter(|name| !name.is_empty())) {
                names.entry(id).or_insert_with(|| name.to_owned());
            }
        }
        Ok(names)
    };
    read_types(game, words, read).unwrap_or_default()
}
