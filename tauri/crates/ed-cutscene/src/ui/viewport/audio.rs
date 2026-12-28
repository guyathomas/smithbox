//! Spoken lines and sound events have different clocks. A voice belongs
//! to the first active line with a voice, and stops when the line leaves.
//! Sound events fire on a crossing, play once, and can overlap.
mod sources;
use crate::{
    core::Cut,
    ui::{
        links::integer,
        scene::Scene,
        talk::{Talk, VOICE_LETTER},
    },
};
use ed_sound::backend::{Player, Sounds, Source};
use sb_contract::{DocId, Project, ProjectType, Result, TaskContext};
use sb_core::reference_helpers::sound_letter;
use sb_edit::Edit;
use sb_render::viewport_host::Stage;
use sb_settings::{Localization, Settings};
pub(super) use sources::Sources;
use std::{
    collections::HashSet,
    sync::Arc,
    time::{Duration, Instant},
};

const PLAYERS: usize = 12;
const MAX_STEP: f32 = 15.;
const EPSILON: f32 = 0.001;
type Id = (u64, Option<char>);
type Entry = (u32, Source);

#[derive(Clone, Copy, PartialEq)]
struct Voice {
    talk: i32,
    field: &'static str,
    key: Id,
}

#[derive(Clone, PartialEq)]
pub(super) struct Caption {
    start: f32,
    end: f32,
    text: Option<String>,
    voice: Option<Voice>,
}
impl Caption {
    pub fn read(p: &Project, scene: &Scene<'_>) -> Vec<Self> {
        scene
            .cut
            .events()
            .filter_map(|e| {
                if !matches!(scene.content.resource_of(e)?.kind(), 27 | 28) {
                    return None;
                }
                let talk = integer(&e.data.parameters, "talkParamId")?;
                let row = Talk::find(p, talk)?;
                let text = row.text().and_then(|found| found.text().filter(|t| !t.is_empty()).map(str::to_owned));
                let voice =
                    row.voice().map(|(field, id)| Voice { talk, field, key: (id as u64, VOICE_LETTER.chars().next()) });
                let start = e.data.start_frame as f32;
                Some(Self { start, end: start + e.data.duration.max(1) as f32, text, voice })
            })
            .collect()
    }
    fn active(&self, frame: f32) -> bool {
        frame >= self.start && frame < self.end
    }
    pub fn lines(all: &[Self], frame: f32) -> Vec<String> {
        all.iter().filter(|c| c.active(frame)).filter_map(|c| c.text.clone()).collect()
    }
}

pub(super) fn stamp(p: &Project) -> Option<(DocId, DocId, Option<u32>)> {
    let sounds = p.parts.get::<Sounds>().ok()?;
    Some((sounds.list_doc(), sounds.edits_doc(), p.documents().version(sounds.edits_doc())))
}

#[derive(Clone)]
pub(super) struct Sound {
    at: f32,
    key: Id,
}
impl Sound {
    pub fn read(game: ProjectType, cut: &Cut) -> Vec<Self> {
        cut.events()
            .filter_map(|e| {
                let fields = &e.data.parameters;
                let id = integer(fields, "seId").filter(|id| *id > 0)?;
                let letter = integer(fields, "seType").filter(|t| *t >= 0).and_then(|t| sound_letter(game, t));
                Some(Self { at: e.data.start_frame as f32, key: (id as u64, letter) })
            })
            .collect()
    }
}

#[derive(Default)]
struct Pending(Vec<(Instant, Id)>);

impl Pending {
    fn ready(&mut self, now: Instant, available: impl Fn(Id) -> bool) -> Vec<Id> {
        let mut ready = Vec::new();
        self.0.retain(|&(at, key)| {
            if now.saturating_duration_since(at) > Duration::from_millis(1500) {
                return false;
            }
            if available(key) {
                ready.push(key);
                false
            } else {
                true
            }
        });
        ready
    }
}

pub(super) struct Audio {
    events: Vec<Sound>,
    captions: Vec<Caption>,
    pub sources: Arc<Sources>,
    pending: Pending,
    voice: Player,
    active: Option<usize>,
    logged: HashSet<i32>,
    players: Vec<Player>,
    next: usize,
    random: u64,
    last: Option<f32>,
}

impl Audio {
    pub fn load(
        cx: &TaskContext,
        events: Vec<Sound>,
        captions: Vec<Caption>,
        reuse: Option<Arc<Sources>>,
    ) -> Result<Option<Self>> {
        let ids = events.iter().map(|event| event.key).chain(captions.iter().filter_map(|line| Some(line.voice?.key)));
        let Some((sources, player)) = Sources::load(cx, ids, reuse)? else {
            return Ok(None);
        };
        Ok(Some(Self {
            events,
            captions,
            sources,
            pending: Pending::default(),
            voice: player.voice(),
            active: None,
            logged: HashSet::new(),
            players: vec![player.voice()],
            next: 0,
            random: 1,
            last: None,
        }))
    }

    pub fn arm(&mut self, frame: f32, playing: bool) {
        if !playing {
            self.stop();
        } else if self.last.is_none() {
            self.last = Some(frame - EPSILON);
        }
    }
    pub fn update(&mut self, now: Instant, frame: f32, playing: bool, settings: &Settings, stage: &Stage) {
        let options = &settings.cutscene_editor;
        let volume = settings.sound_editor.SoundEditor_Volume;
        let active = if playing && options.CutsceneEditor_Play_Voices {
            self.captions.iter().position(|c| c.active(frame) && c.voice.is_some())
        } else {
            None
        };
        if self.active != active {
            self.voice.stop();
            self.active = None;
            if let Some((i, voice)) = active.and_then(|i| Some((i, self.captions[i].voice?))) {
                // Keep waiting only while this line remains active. Once its
                // sound has ended it must not start again on the same line.
                if let Some(choices) = self.sources.get(voice.key) {
                    self.active = Some(i);
                    if options.CutsceneEditor_Diagnostics_Log && self.logged.insert(voice.talk) {
                        let words = stage.host.shared.get::<Localization>();
                        let label =
                            self.sources.label(voice.key).unwrap_or_else(|| words.get("CUTSCENE_Voice_Log_No_Event"));
                        let description =
                            words.format("CUTSCENE_Voice_Log", &[&voice.talk, &voice.field, &voice.key.0, &label]);
                        tracing::info!("{description}");
                    }
                    if let Some(entry) = choices.first() {
                        play(&self.voice, entry, volume);
                    }
                }
            }
        }
        if !playing || !options.CutsceneEditor_Play_Sounds {
            self.pending.0.clear();
            if self.last.take().is_some() {
                for player in &self.players {
                    player.stop()
                }
            }
            return;
        }
        let mut ready = self.pending.ready(now, |id| self.sources.get(id).is_some());
        if let Some(from) = crossing(self.last.replace(frame), frame) {
            for event in self.events.iter().filter(|s| s.at > from && s.at <= frame) {
                if self.sources.get(event.key).is_none() {
                    self.pending.0.push((now, event.key));
                } else {
                    ready.push(event.key);
                }
            }
        }
        for key in ready {
            let Some(options) = self.sources.get(key).filter(|v| !v.is_empty()) else {
                continue;
            };
            self.random = self.random.wrapping_mul(6364136223846793005).wrapping_add(1);
            let entry = &options[(self.random >> 32) as usize % options.len()];
            let free = self
                .players
                .iter()
                .position(|p| p.idle_for(&entry.1))
                .or_else(|| self.players.iter().position(|p| !p.is_active()));
            let index = match free {
                Some(i) => i,
                None if self.players.len() < PLAYERS => {
                    self.players.push(self.players[0].voice());
                    self.players.len() - 1
                }
                None => {
                    let oldest = self.next;
                    self.next = (oldest + 1) % self.players.len();
                    oldest
                }
            };
            play(&self.players[index], entry, volume);
        }
    }
    pub fn stop(&mut self) {
        self.voice.stop();
        self.active = None;
        self.pending.0.clear();
        self.last = None;
        for p in &self.players {
            p.stop()
        }
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        self.stop();
    }
}
fn play(p: &Player, entry: &Entry, volume: f32) {
    p.set_volume(volume);
    p.set_looping(false);
    p.play(entry.0, entry.1.clone());
}
fn crossing(last: Option<f32>, frame: f32) -> Option<f32> {
    let from = last.unwrap_or(frame - EPSILON);
    if frame < from {
        Some(-EPSILON)
    } else {
        (frame - from <= MAX_STEP).then_some(from)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pending_sounds_fire_once_per_event_and_skip_missed_cues() {
        let start = Instant::now();
        let one = (1, Some('x'));
        let two = (2, None);
        let mut waiting = Pending(vec![(start, one), (start, two), (start, one)]);
        assert!(waiting.ready(start, |_| false).is_empty());
        assert_eq!(waiting.ready(start + Duration::from_millis(1500), |id| id == one), vec![one, one]);
        assert!(waiting.ready(start + Duration::from_millis(1501), |_| true).is_empty());
        assert!(waiting.0.is_empty());
    }

    #[test]
    fn crossing_starts_at_the_cursor_and_ignores_long_seeks() {
        assert_eq!(crossing(None, 0.), Some(-EPSILON));
        assert_eq!(crossing(None, 35.), Some(35. - EPSILON));
        assert_eq!(crossing(Some(5.), 20.), Some(5.));
        assert_eq!(crossing(Some(5.), 20.1), None);
        assert_eq!(crossing(Some(5.), 1.), Some(-EPSILON));
    }
    #[test]
    fn all_active_subtitles_keep_timeline_order() {
        let line = |text: &str, start| Caption { start, end: start + 2., voice: None, text: Some(text.to_owned()) };
        let lines = [line("two", 2.), line("one", 1.)];
        assert_eq!(Caption::lines(&lines, 2.), ["two", "one"]);
        assert_eq!(Caption::lines(&lines, 3.), ["two"]);
        assert!(Caption::lines(&lines, 4.).is_empty());
    }
}
