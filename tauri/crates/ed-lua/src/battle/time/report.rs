use super::{
    data::{animation_name, Kind},
    Time,
};
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

#[derive(Clone, Copy, Serialize, TS)]
#[ts(rename = "LuaLogCategory")]
pub(in crate::battle) enum Category {
    Event,
    Effect,
    Bullet,
    SpEffect,
    Problem,
}

#[derive(Clone, Serialize, TS)]
#[ts(rename = "LuaTimeLog")]
pub(in crate::battle) struct Log {
    pub scene: f32,
    pub animation: String,
    pub time: f32,
    pub kind: Category,
    pub name: String,
    pub detail: String,
}

#[derive(Serialize, TS)]
#[ts(rename = "LuaTimeEvent")]
struct Row {
    name: String,
    start: f32,
    end: Option<f32>,
    summary: String,
}

#[derive(Serialize, TS)]
#[ts(rename = "LuaTimeClip")]
struct Clip {
    name: String,
    time: f32,
    duration: f32,
    source: Option<String>,
    imported: Option<String>,
    fired: usize,
    events: Vec<Row>,
}

#[derive(Serialize, TS)]
#[ts(rename = "LuaTimeReport")]
pub(in crate::battle) struct Report {
    available: bool,
    effects: bool,
    problem: Option<String>,
    current: Option<Clip>,
    log_revision: u32,
    active: Vec<String>,
    bullets: usize,
    running: usize,
}

impl Time {
    pub fn report(&self, words: &Localization) -> Report {
        let current = self.current.as_ref().map(|play| {
            let seq = play.sequence.as_ref();
            let events = seq
                .into_iter()
                .flat_map(|s| &s.events)
                .map(|notice| {
                    let name = match notice.kind {
                        Kind::Effect(spawn) => {
                            format!("{}  ({})", notice.name, words.format("LUA_TAE_Effect_Short", &[&spawn.id]))
                        }
                        _ => notice.name.clone(),
                    };
                    Row {
                        name,
                        start: notice.start,
                        end: (notice.end < f32::MAX).then_some(notice.end),
                        summary: notice.summary.clone(),
                    }
                })
                .collect();
            Clip {
                name: animation_name(play.clip.id),
                time: play.clip.time,
                duration: play.clip.duration,
                source: seq.map(|s| s.source.clone()),
                imported: seq.and_then(|s| s.imported).map(animation_name),
                fired: play.fired,
                events,
            }
        });
        Report {
            available: self.prepared.data.available,
            effects: self.prepared.source.fx,
            problem: self.prepared.problem.clone(),
            current,
            log_revision: self.log_revision,
            active: self.specials.values().map(|s| s.label.clone()).collect(),
            bullets: self.bullets.iter().filter(|b| self.now <= b.start + b.result.duration + 1.0).count(),
            running: self.effect_count,
        }
    }
}
