//! Resolve playable events on the worker, not on the drawing thread.
//! Several short, overlapping sounds must not disturb the Sound Editor.
use crate::playback::{Clock, Event, Take};
use crate::tae_data::{TimeActAssets, TimeActDef};
use ed_sound::backend::{load_bank, Player, Sounds, Source};
use sb_contract::{DocId, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::AliasType;
use sb_scripts::tae::ParamValue;
use std::sync::Arc;

const VOICES: usize = 8;
const MAX_STEP: f32 = 0.5;
const EPSILON: f32 = 0.0001;

pub fn stamp(p: &Project) -> Option<(DocId, DocId, Option<u32>)> {
    let sounds = p.parts.get::<Sounds>().ok()?;
    Some((sounds.list_doc(), sounds.edits_doc(), p.documents().version(sounds.edits_doc())))
}

fn number(event: &Event, def: &TimeActDef) -> Option<u64> {
    let alias = def.alias_parameter(event.kind, AliasType::Sounds);
    let key =
        alias.or_else(|| def.event(event.kind)?.name.to_ascii_lowercase().contains("sound").then_some("SoundID"))?;
    let number = match event.parameters.get(key)? {
        ParamValue::U64(n) => i64::try_from(*n).ok()?,
        ParamValue::S64(n) => *n,
        value => {
            let raw = crate::tae_edit::numbers::to_number(value)?.round_ties_even();
            if !raw.is_finite() || raw >= i64::MAX as f64 {
                return None;
            }
            raw as i64
        }
    };
    (number > 0).then_some(number as u64)
}

struct Sound {
    index: usize,
    choices: Vec<(u32, Source)>,
}

pub struct Audio {
    events: Vec<Sound>,
    players: Vec<Player>,
    oldest: usize,
    random: u64,
    last: Option<f32>,
    pub missing: usize,
}

impl Audio {
    pub fn load(cx: &TaskContext, take: &Take, def: &TimeActDef) -> Result<Option<Self>> {
        let Some((files, player, events)) = cx.read(|p| {
            let Ok(sounds) = p.parts.get::<Sounds>() else { return Ok(None) };
            let assets = p.parts.get::<TimeActAssets>()?;
            let events = take
                .events
                .0
                .iter()
                .enumerate()
                .filter_map(|(index, event)| {
                    let letter = event
                        .integer("SoundType")
                        .and_then(|n| assets.sound_type_letter(n))
                        .and_then(|s| s.chars().next());
                    Some((index, number(event, def)?, letter))
                })
                .collect::<Vec<_>>();
            Ok(Some((sounds.files().clone(), sounds.player().clone(), events)))
        })?
        else {
            return Ok(None);
        };
        if events.is_empty() {
            return Ok(None);
        }
        let mut loaded = vec![];
        let total = events.len();
        for (index, id, letter) in events {
            cx.check()?;
            let Some(found) = files.find_event_number(&|| cx.check(), id, letter)? else { continue };
            let Some(bank) = files.banks.get(found.bank) else { continue };
            let source = match load_bank(cx, bank.id) {
                Ok(loaded) => loaded,
                Err(error) => {
                    cx.check()?;
                    tracing::debug!("Sound bank {} not available: {}", bank.name, error);
                    continue;
                }
            };
            let Some(event) = source.find_event(&found.event) else { continue };
            let choices = cx.read(|p| {
                let sounds = p.parts.get::<Sounds>()?;
                if !Arc::ptr_eq(&files, sounds.files())
                    || sounds.loaded(found.bank).is_none_or(|current| !Arc::ptr_eq(current, &source))
                {
                    return Ok(Vec::new());
                }
                Ok(source.events[event]
                    .sounds
                    .iter()
                    .filter_map(|&sound| Some((source.sound_id(sound), sounds.source(found.bank, &source, sound)?)))
                    .collect())
            })?;
            if !choices.is_empty() {
                loaded.push(Sound { index, choices })
            }
        }
        let missing = total - loaded.len();
        let players = vec![player.voice()];
        let random = u64::from(take.uid) + 1;
        Ok(Some(Self { events: loaded, players, oldest: 0, random, last: None, missing }))
    }

    pub fn stop(&mut self) {
        for player in &self.players {
            player.stop()
        }
        self.last = None;
    }

    pub fn count(&self) -> usize {
        self.events.len()
    }

    pub fn update(&mut self, take: &Take, clock: &Clock, volume: f32, enabled: bool, states: bool) {
        let previous = self.last;
        self.last = clock.playing.then_some(clock.time);
        let Some(to) = self.last.filter(|_| enabled) else { return };
        let Some(from) = start_of_step(previous, to) else { return };
        for sound in &self.events {
            let event = &take.events.0[sound.index];
            if event.start <= from || event.start > to || states && !event.enabled(&clock.disabled) {
                continue;
            }
            self.random = self.random.wrapping_mul(6364136223846793005).wrapping_add(1);
            let (id, source) = &sound.choices[((self.random >> 32) as usize) % sound.choices.len()];
            let available = self
                .players
                .iter()
                .position(|p| p.idle_for(source))
                .or_else(|| self.players.iter().position(|p| !p.is_active()));
            let index = match available {
                Some(i) => i,
                None if self.players.len() < VOICES => {
                    self.players.push(self.players[0].voice());
                    self.players.len() - 1
                }
                None => {
                    let i = self.oldest;
                    self.oldest = (self.oldest + 1) % VOICES;
                    i
                }
            };
            let player = &self.players[index];
            player.set_volume(volume);
            player.set_looping(false);
            player.play(*id, source.clone());
        }
    }
}

/// A seek while paused triggers nothing. A wrap includes frame zero
/// and a first play at a cursor does not replay all preceding events.
fn start_of_step(previous: Option<f32>, to: f32) -> Option<f32> {
    match previous {
        None => Some(to - EPSILON),
        Some(from) if to < from => Some(-EPSILON),
        Some(from) if to - from <= MAX_STEP => Some(from),
        Some(_) => None,
    }
}

#[test]
fn autoplay_includes_frame_zero_before_the_first_audio_step() {
    let mut options = sb_settings::Settings::default().time_act_editor;
    options.TimeActEditor_Auto_Play_Animation = true;
    let take = Take {
        uid: 1,
        id: 1,
        name: "a000_000001".into(),
        events: Arc::default(),
        selected: None,
        layers: Default::default(),
    };
    let mut clock = Clock::default();
    clock.select(None, Some(&take), &options, None);
    clock.advance(0.49, &take, &options);
    assert!(!clock.playing);
    clock.advance(0.02, &take, &options);
    assert!(clock.playing);
    assert_eq!(start_of_step(None, clock.time), Some(-EPSILON));
    let previous = clock.time;
    clock.advance(0.02, &take, &options);
    assert_eq!(clock.time, 0.02);
    assert_eq!(start_of_step(Some(previous), clock.time), Some(0.));
}

#[test]
fn sound_crossings_exclude_scrubs_and_include_a_loop_start() {
    assert_eq!(start_of_step(None, 0.), Some(-EPSILON));
    assert!(start_of_step(None, 3.).unwrap() > 2.99);
    assert_eq!(start_of_step(Some(3.), 0.001), Some(-EPSILON));
    assert_eq!(start_of_step(Some(1.), 1.5), Some(1.));
    assert_eq!(start_of_step(Some(1.), 1.501), None);
}
