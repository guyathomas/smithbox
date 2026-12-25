//! Which animations use a behavior, and the states that play them (`RowNameAnimationIndex.cs`). Read from the saved files.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread;

use ed_havok::bank::Source;
use ed_havok::behavior_core::{int, text, Behavior, Symbols};
use ed_tae::tae_data::{read_time_acts, Reading, SourceRules, TimeActAssets, TimeActDef};
use sb_contract::{AppError, ErrorCode, Part, Project, Result, TaskContext};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{FileEntry, FileKind, ProjectModel};
use sb_project::vfs::ProjectFiles;
use sb_scripts::tae::ParamValue;
use sb_settings::{Localization, Settings};

const JUDGE: &str = "BehaviorJudgeID";

/// What the time acts and the behavior files of a character say.
#[derive(Debug)]
pub(super) struct Character {
    /// As it was asked for: `c0000`.
    pub name: String,
    rules: SourceRules,
    /// The full ids of the animations with an event that has this judge ID, in order. The ID is added to the variation.
    pub of_variation: BTreeMap<i32, Vec<i64>>,
    /// The same for events whose judge ID is the ID of the row.
    pub common: BTreeMap<i32, Vec<i64>>,
    /// The name of the state that plays an animation.
    states: HashMap<i64, String>,
}

impl Character {
    pub fn state(&self, animation: i64) -> Option<&str> {
        // The selectors of the player have the ID within the category
        let found = self.states.get(&animation).or_else(|| self.states.get(&(animation % self.rules.category_size())));
        found.map(String::as_str)
    }

    pub fn animation_name(&self, animation: i64) -> String {
        self.rules.animation_name(animation)
    }
}

/// The characters that were read, by their names in lower case. They stay until the project closes or the user wants them
/// read again.
#[derive(Debug, Default)]
pub(super) struct Characters(HashMap<String, Arc<Character>>);

impl Part for Characters {}

impl Characters {
    pub fn get(&self, name: &str) -> Option<&Arc<Character>> {
        self.0.get(&to_lower_invariant(name))
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// The binder with the time acts of a character.
pub(super) fn time_acts<'a>(model: &'a ProjectModel, name: &str) -> Option<&'a FileEntry> {
    let is_its = |entry: &&FileEntry| {
        entry.path.key().starts_with("/chr") && to_lower_invariant(&entry.name) == to_lower_invariant(name)
    };
    model.locator.list(FileKind::TimeActs).iter().find(is_its)
}

/// What the files are read with, outside of the lock.
struct Reader {
    model: ProjectModel,
    files: ProjectFiles,
    reading: Reading,
    events: Option<Arc<TimeActDef>>,
    /// `None` for a game whose Havok files can't be read.
    havok: Option<Source>,
}

impl Reader {
    fn new(cx: &TaskContext, project: &Project) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?.clone();
        let reading = Reading::of(project)?;
        let assets = match project.parts.get::<TimeActAssets>() {
            Ok(assets) => assets.clone(),
            // The Time Act Editor is off
            Err(_) => {
                let settings = cx.shared().get::<Settings>();
                TimeActAssets::load(model.descriptor.project_type, &settings, &reading.text).0
            }
        };
        let events = assets.def("Character").cloned();
        Ok(Self { files: model.files.clone(), havok: Source::of(project).ok(), model, reading, events })
    }

    fn read(&self, cx: &TaskContext, name: &str) -> Result<Option<Character>> {
        let Some(entry) = time_acts(&self.model, name) else { return Ok(None) };
        let rules = SourceRules::new(self.model.descriptor.project_type, &entry.path);
        let mut character = Character {
            name: name.to_owned(),
            rules,
            of_variation: BTreeMap::new(),
            common: BTreeMap::new(),
            states: HashMap::new(),
        };
        for file in read_time_acts(self.files.fs(), &entry.path, rules, &self.reading.format)? {
            cx.check()?;
            let (Some(events), Some(parsed)) = (&self.events, self.reading.parse(&file)) else { continue };
            let big_endian = parsed.data.big_endian;
            for animation in &parsed.data.animations {
                let id = rules.full_id(file.category, animation.id);
                for event in &animation.events {
                    let judge = events.parameters(event, big_endian).and_then(|(_, values)| judge(values.get(JUDGE)?));
                    let Some(judge) = judge else { continue };
                    let is_common =
                        events.field(event.event_type, JUDGE).is_some_and(|field| field.behavior_ref == "Common");
                    let animations = if is_common { &mut character.common } else { &mut character.of_variation };
                    let animations = animations.entry(judge).or_default();
                    if !animations.contains(&id) {
                        animations.push(id);
                    }
                }
            }
        }
        character.common.values_mut().chain(character.of_variation.values_mut()).for_each(|ids| ids.sort_unstable());
        self.read_states(cx, &mut character)?;
        Ok(Some(character))
    }

    fn read_states(&self, cx: &TaskContext, character: &mut Character) -> Result<()> {
        let name = to_lower_invariant(&character.name);
        let binders = self.model.locator.list(FileKind::HavokBehaviors);
        let binder = binders.iter().find(|entry| to_lower_invariant(&entry.name) == name);
        let (Some(binder), Some(havok)) = (binder, &self.havok) else { return Ok(()) };
        let mut files = Vec::new();
        let failed = havok.visit_behaviors(
            &binder.path,
            false,
            |_| true,
            |file, document| {
                cx.check()?;
                let Some(symbols) = Symbols::new(&document) else { return Ok(()) };
                let file = to_lower_invariant(file.rsplit(['/', '\\']).next().unwrap_or(file));
                files.push((!file.starts_with(&name), states(Behavior::new(&document, &symbols))));
                Ok(())
            },
        )?;
        for (file, error) in failed {
            tracing::warn!("{file}: {error}");
        }
        // Those of the character's own graph win over the ones that it shares with others
        files.sort_by_key(|(is_shared, _)| *is_shared);
        for (animation, state) in files.into_iter().flat_map(|(_, states)| states) {
            character.states.entry(animation).or_insert(state);
        }
        Ok(())
    }
}

fn judge(value: &ParamValue) -> Option<i32> {
    let judge = match *value {
        ParamValue::U8(value) => i32::from(value),
        ParamValue::S8(value) => i32::from(value),
        ParamValue::U16(value) => i32::from(value),
        ParamValue::S16(value) => i32::from(value),
        ParamValue::S32(value) => value,
        ParamValue::U32(value) => i32::try_from(value).ok()?,
        ParamValue::S64(value) => i32::try_from(value).ok()?,
        ParamValue::U64(value) => i32::try_from(value).ok()?,
        _ => return None,
    };
    (judge >= 0).then_some(judge)
}

/// The state that each selector of a file is in, by the ID of its animation. The first selector with an ID counts.
fn states(behavior: Behavior) -> HashMap<i64, String> {
    let mut states = HashMap::new();
    for selector in &behavior.symbols.selectors {
        let Some(record) = behavior.record(selector) else { continue };
        let Some(animation) = int(record, "animId").filter(|id| *id >= 0) else { continue };
        let animation = i64::from(animation);
        if states.contains_key(&animation) {
            continue;
        }
        let state = behavior.owning_state(selector).map_or("", |state| behavior.text(state, "name"));
        let name = if state.trim().is_empty() { without_kind(text(record, "name")) } else { state };
        if !name.trim().is_empty() {
            states.insert(animation, name.trim().to_owned());
        }
    }
    states
}

/// The name of a selector ends with what it is.
fn without_kind(name: &str) -> &str {
    let at = name.len().saturating_sub(5);
    match name.get(at..) {
        Some(end) if end.eq_ignore_ascii_case("_CMSG") => &name[..at],
        _ => name,
    }
}

/// Reads the characters that weren't read yet. One that can't be read is in the log, and its rows get no names from it.
pub(super) fn load(cx: &TaskContext, names: &[String]) -> Result<()> {
    let is_missing = |characters: Option<&Characters>, name: &str| characters.is_none_or(|all| all.get(name).is_none());
    let Some((reader, missing)) = cx.read(|project| {
        let characters = project.parts.get::<Characters>().ok();
        let missing: Vec<_> = names.iter().filter(|name| is_missing(characters, name)).cloned().collect();
        match missing.is_empty() {
            true => Ok(None),
            false => Ok(Some((Reader::new(cx, project)?, missing))),
        }
    })?
    else {
        return Ok(());
    };
    let words = cx.shared().get::<Localization>();
    tracing::info!("{}", words.format("PARAM_RowNameGen_Log_Reading_Animations", &[&missing.len()]));

    let (next, done) = (AtomicUsize::new(0), Mutex::new(0));
    let work = || -> Result<()> {
        while let Some(name) = missing.get(next.fetch_add(1, Relaxed)) {
            cx.check()?;
            match reader.read(cx, name) {
                Ok(None) => {}
                // Kept at once, so that they are still there after the user cancelled
                Ok(Some(character)) => cx.edit(|project| {
                    let characters = &mut project.parts.get_or_default::<Characters>().0;
                    characters.insert(to_lower_invariant(name), Arc::new(character));
                    Ok(())
                })?,
                Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
                Err(error) => {
                    let message = words.format("PARAM_RowNameGen_Log_Animation_Read_Failed", &[name]);
                    tracing::error!("{message} {error}");
                }
            }
            let mut done = done.lock().unwrap_or_else(|error| error.into_inner());
            *done += 1;
            cx.message(words.format("PARAM_RowNameGen_Progress", &[&*done, &missing.len(), name]));
            cx.progress(*done, missing.len())?;
        }
        Ok(())
    };
    cx.message(words.format("PARAM_RowNameGen_Progress", &[&0, &missing.len(), &missing[0]]));
    cx.progress(0, missing.len())?;
    // Each has a binder of its own to decompress, so that all cores at once would need much memory
    let count = thread::available_parallelism().map_or(1, |count| count.get().div_ceil(2)).min(missing.len());
    thread::scope(|scope| {
        let workers: Vec<_> = (0..count).map(|_| scope.spawn(work)).collect();
        let broke = |_| Err(AppError::internal(words.get("PARAM_RowNameGen_Log_Animation_Load_Failed")));
        // All of them, so that none is left when one failed
        let results: Vec<_> = workers.into_iter().map(|worker| worker.join().unwrap_or_else(broke)).collect();
        results.into_iter().collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selector_without_its_kind() {
        assert_eq!(without_kind("AttackRight_CMSG"), "AttackRight");
        assert_eq!(without_kind("Idle_cmsg"), "Idle");
        assert_eq!(without_kind("CMSG"), "CMSG");
        assert_eq!(judge(&ParamValue::S32(-1)), None);
        assert_eq!(judge(&ParamValue::U16(300)), Some(300));
    }
}
