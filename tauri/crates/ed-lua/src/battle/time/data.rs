//! A character's animation events, read on a worker. Prefer open Time
//! Act sources (including unsaved edits) to a fallback read while the
//! editor is still scanning. An import never crosses the source boundary.
use super::super::{floor::Floors, player::ClipTurn};
use ed_tae::playback::{Event, Events};
use ed_tae::tae_data::{
    open_source, read_copy, Reading, SimulationRole as Role, SourceKind, SourceRules, TimeActAssets, TimeActBanks,
    TimeActDef, TimeActEntry,
};
use sb_contract::{DocId, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::{animation_sets, FileKind, ProjectModel};
use sb_settings::Localization;
use std::collections::HashMap;
use std::sync::Arc;

pub(in crate::battle) fn animation_name(id: i64) -> String {
    format!("a{:03}_{:06}", id / 1_000_000, id % 1_000_000)
}

#[derive(Default)]
pub(in crate::battle) struct Timelines {
    pub available: bool,
    pub sequences: HashMap<i64, Arc<Sequence>>,
    observed: Vec<(String, Option<(DocId, u32)>)>,
}

pub(super) struct Sequence {
    pub source: String,
    pub imported: Option<i64>,
    pub events: Vec<Notice>,
    pub turns: Vec<(f32, f32, f32)>,
    pub blend: Option<f32>,
}

pub(super) struct Notice {
    pub start: f32,
    pub end: f32,
    pub name: String,
    pub summary: String,
    pub kind: Kind,
}

pub(super) use super::super::effects::Effect as Spawn;

#[derive(Clone, Copy)]
pub(super) struct Fire {
    pub judge: Option<i32>,
    pub common: bool,
    pub dummy: i32,
}

#[derive(Clone)]
pub(super) enum Kind {
    None,
    NoTemplate,
    Mask { permanent: bool, bits: [Option<bool>; 32] },
    Special(i32),
    Effect(Spawn),
    Bullet(Fire),
}

struct Source {
    name: String,
    rules: SourceRules,
    entries: Vec<TimeActEntry>,
    version: Option<(DocId, u32)>,
}

fn current(project: &Project, name: &str) -> Option<(u32, Option<(DocId, u32)>)> {
    let bank = project.parts.get::<TimeActBanks>().ok()?;
    let source = bank.sources(SourceKind::Character).find(|s| s.name.eq_ignore_ascii_case(name))?;
    let version = source.open().and_then(|s| project.documents().version(s.doc).map(|v| (s.doc, v)));
    Some((source.uid, version))
}

fn source(cx: &TaskContext, model: &ProjectModel, set: &str) -> Result<Option<Source>> {
    if let Some((uid, _)) = cx.read(|p| Ok(current(p, set)))? {
        open_source(cx, uid)?;
        return cx.read(|project| {
            let source = project.parts.get::<TimeActBanks>()?.source(uid)?;
            Ok(Some(Source {
                name: source.name.clone(),
                rules: source.rules,
                entries: source.entries().to_vec(),
                version: current(project, set).and_then(|(_, version)| version),
            }))
        });
    }
    let Some(entry) = model
        .locator
        .list(FileKind::TimeActs)
        .iter()
        .find(|e| e.folder().to_ascii_lowercase().starts_with("/chr") && e.name.eq_ignore_ascii_case(set))
    else {
        return Ok(None);
    };
    let rules = SourceRules::new(model.descriptor.project_type, &entry.path);
    let reading = cx.read(Reading::of)?;
    let entries = read_copy(&model.files, &entry.path, rules, &reading, &|| cx.check())?;
    Ok(Some(Source { name: entry.name.clone(), rules, entries, version: None }))
}

impl Timelines {
    pub fn load(
        cx: &TaskContext,
        model: &ProjectModel,
        animations: &str,
        floors: &Floors,
        material: i32,
    ) -> Result<Self> {
        let Some(assets) = cx.read(|p| Ok(p.parts.get::<TimeActAssets>().ok().cloned()))? else {
            return Ok(Self::default());
        };
        let words = cx.shared().get::<Localization>();
        let mut data = Self { available: true, ..Default::default() };
        for set in animation_sets(animations) {
            cx.check()?;
            let source = match source(cx, model, &set) {
                Ok(source) => source,
                Err(error) => {
                    cx.check()?;
                    tracing::warn!("{}: {error}", words.format("LUA_TAE_Read_Failed", &[&set]));
                    None
                }
            };
            data.observed.push((set, source.as_ref().and_then(|s| s.version)));
            let Some(source) = source else { continue };
            let def = assets.def(&source.name).map(Arc::as_ref);
            let mut by_id = HashMap::new();
            for entry in &source.entries {
                let Some(tae) = &entry.time_act else { continue };
                for animation in &tae.animations {
                    by_id.entry(entry.full_id(source.rules, animation)).or_insert((entry, animation));
                }
            }
            for (&id, &(mut entry, mut animation)) in &by_id {
                if data.sequences.contains_key(&id) {
                    continue;
                }
                cx.check()?;
                let mut imported = None;
                for _ in 0..4 {
                    if !animation.events.is_empty() {
                        break;
                    }
                    let Some(import) = animation.import().filter(|i| i.with_events) else { break };
                    let Some(&target) = by_id.get(&import.id) else { break };
                    imported = Some(import.id);
                    (entry, animation) = target;
                }
                let events = Events::read(animation, def, entry.big_endian());
                let context = Decode { words: &words, def, floors, material };
                let sequence =
                    Sequence::new(&format!("{} {}", source.name, entry.file.name), imported, events, context);
                data.sequences.insert(id, Arc::new(sequence));
            }
        }
        Ok(data)
    }

    pub fn matches(&self, project: &Project) -> bool {
        self.available == project.parts.get::<TimeActAssets>().is_ok()
            && self.observed.iter().all(|(name, was)| current(project, name).and_then(|(_, version)| version) == *was)
    }
}

struct Decode<'a> {
    words: &'a Localization,
    def: Option<&'a TimeActDef>,
    floors: &'a Floors,
    material: i32,
}

impl Sequence {
    fn new(name: &str, imported: Option<i64>, mut events: Events, context: Decode) -> Self {
        events.0.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut turns = vec![];
        let mut blend = None;
        let notices = events
            .0
            .iter()
            .enumerate()
            .map(|(index, event)| {
                let role = event.simulation.role;
                let template = context.def.and_then(|d| d.event(event.kind));
                let name = template
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| context.words.format("LUA_TAE_Event_Type", &[&event.kind]));
                if role == Role::TurnSpeed {
                    if let Some(speed) = event.float("TurnSpeed") {
                        turns.push((event.start, event.end, speed));
                    }
                } else if role == Role::Blend && event.end < f32::MAX {
                    blend.get_or_insert((event.end - event.start).max(0.0));
                }
                let mut summary = event
                    .parameters
                    .iter()
                    .take(4)
                    .map(|(key, value)| format!("{key} {value}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                if event.parameters.len() > 4 {
                    summary.push_str(", …");
                }
                let kind = if template.is_none() { Kind::NoTemplate } else { context.kind(event, index) };
                Notice { start: event.start, end: event.end, name, summary, kind }
            })
            .collect();
        Self { source: name.to_owned(), imported, events: notices, turns, blend }
    }

    pub fn turn(&self, time: f32) -> ClipTurn {
        if self.turns.is_empty() {
            return ClipTurn::Face;
        }
        ClipTurn::Events(self.turns.iter().rev().find(|&&(start, end, _)| start <= time && time < end).map(|t| t.2))
    }

    pub fn masks(&self, time: f32) -> [Option<bool>; 32] {
        let mut values = [None; 32];
        for event in &self.events {
            if event.start > time {
                break;
            }
            let Kind::Mask { permanent, bits } = &event.kind else { continue };
            if *permanent || time < event.end {
                for (value, bit) in values.iter_mut().zip(bits) {
                    if bit.is_some() {
                        *value = *bit;
                    }
                }
            }
        }
        values
    }
}

impl Decode<'_> {
    fn kind(&self, event: &Event, index: usize) -> Kind {
        let Some(def) = self.def else { return Kind::NoTemplate };
        let role = event.simulation.role;
        match role {
            Role::DrawMask | Role::HideMask | Role::ShowMask => {
                let mut bits = [None; 32];
                for (i, bit) in bits.iter_mut().enumerate() {
                    let Some(value) = event.float(&format!("Mask{i}")) else { break };
                    let mask = value as i32;
                    *bit = match role {
                        Role::DrawMask => match mask {
                            0 => Some(false),
                            1 => Some(true),
                            _ => None,
                        },
                        Role::HideMask => (mask != 0).then_some(false),
                        _ => (mask != 0).then_some(true),
                    };
                }
                return Kind::Mask { permanent: role == Role::DrawMask, bits };
            }
            Role::AddSpEffect => {
                let key = event
                    .parameters
                    .keys()
                    .find(|k| def.field(event.kind, k).is_some_and(|f| f.param_ref == "SpEffectParam"));
                if let Some(id) = key.and_then(|k| event.integer(k)).filter(|id| *id > 0) {
                    return Kind::Special(id);
                }
            }
            Role::Bullet => {
                return Kind::Bullet(Fire {
                    judge: event.integer("BehaviorJudgeID"),
                    common: def.field(event.kind, "BehaviorJudgeID").is_some_and(|f| f.behavior_ref == "Common"),
                    dummy: event.integer("DummyPolyID").unwrap_or(-1),
                })
            }
            Role::Attack | Role::Throw | Role::CastMagic => return Kind::None,
            _ => {}
        }
        super::super::effects::cue(event, index, def, self.floors, self.material).map_or(Kind::None, Kind::Effect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlapping_turn_windows_use_last_event_and_half_open_intervals() {
        let clip = Sequence {
            source: "test".into(),
            imported: None,
            events: vec![],
            blend: None,
            turns: vec![(0., 1., 30.), (0.25, 0.5, -1.), (0.75, 1.5, 0.)],
        };
        for row in crate::battle::tests::fixture()["Turns"].as_array().unwrap() {
            let time = row["Time"].as_f64().unwrap() as f32;
            let ClipTurn::Events(value) = clip.turn(time) else { panic!("missing events") };
            assert_eq!(value.map(f64::from), row["Speed"].as_f64());
        }
    }
    #[test]
    fn a_temporary_draw_mask_expires_back_to_the_permanent_bits() {
        let mask = |start, end, permanent, state| {
            let mut bits = [None; 32];
            bits[2] = Some(state);
            Notice { start, end, name: String::new(), summary: String::new(), kind: Kind::Mask { permanent, bits } }
        };
        let clip = Sequence {
            source: "test".into(),
            imported: None,
            events: vec![mask(1., 1.5, true, true), mask(2., 3., false, false)],
            blend: None,
            turns: vec![],
        };
        assert_eq!(clip.masks(0.)[2], None);
        assert_eq!(clip.masks(1.8)[2], Some(true));
        assert_eq!(clip.masks(2.)[2], Some(false));
        assert_eq!(clip.masks(3.)[2], Some(true));
        assert!(matches!(clip.turn(0.), ClipTurn::Face));
    }
}
