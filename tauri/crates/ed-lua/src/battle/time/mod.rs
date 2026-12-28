//! Time Act in LuaViewer. Clip time can restart. Scene time only moves
//! forward, so a bullet or a timed SpEffect can survive a clip change.
mod bullets;
mod data;
mod report;

use super::{
    character::{Body, Character, Playing},
    floor::Floors,
    player::ClipTurn,
};
use bullets::{Bullet, Launch, Resolver, Tables};
use data::{Kind, Notice, Sequence, Spawn, Timelines};
use ed_fx::{
    core::FxBank,
    display::{Cue, Library, Player},
};
use sb_contract::{DocId, Project, ProjectType, Result, TaskContext};
use sb_io::{Matrix4x4, Vector3};
use sb_project::project_model::ProjectModel;
use sb_render::{debug_primitives::Lines, editor::Assets, viewport_host::Stage};
use sb_settings::{Localization, LuaEditorSettings, Settings};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
};

pub(super) use data::animation_name;
use report::Category;
pub(super) use report::{Log, Report};

const MAX_LOG: usize = 300;
const LINGER: f32 = 20.0;

#[derive(Default, PartialEq, Eq)]
struct Sources {
    params: Vec<(DocId, u64)>,
    floors: Vec<(DocId, u64)>,
    material: i32,
    fx: bool,
    show: [bool; 5],
}

impl Sources {
    fn of(p: &Project, settings: &Settings, floors: &Floors) -> Self {
        let cfg = &settings.lua_editor;
        Self {
            params: Tables::versions(p),
            floors: floors.versions(),
            material: settings.time_act_editor.TimeActEditor_Floor_Material,
            fx: p.parts.get::<FxBank>().is_ok(),
            show: [
                cfg.LuaEditor_TimeAct_Effects,
                cfg.LuaEditor_TimeAct_Bullets,
                cfg.LuaEditor_Display_Tae_Effects,
                cfg.LuaEditor_Display_Bullet_Effects,
                cfg.LuaEditor_Display_Hit_Effects,
            ],
        }
    }
}

/// All loading, unwrapping imports, resolving rows and building FX
/// resources happens before the new actor is eligible to play.
#[derive(Default)]
pub(super) struct Prepared {
    data: Timelines,
    tables: Tables,
    source: Sources,
    library: Option<Arc<Library>>,
    pub problem: Option<String>,
}

impl Prepared {
    pub fn load(
        cx: &TaskContext,
        project: &ProjectModel,
        character: &Character,
        variation: Option<i32>,
        stage: &Stage,
        assets: &Assets,
    ) -> Result<Self> {
        let name = &character.name;
        let settings = cx.shared().get::<Settings>();
        let (source, tables, floors) = cx.read(|p| {
            let floors = Floors::of(p);
            Ok((Sources::of(p, &settings, &floors), Tables::of(p, name), floors))
        })?;
        let data = Timelines::load(cx, project, character.animations(), &floors, source.material)?;
        let mut library = None;
        let mut problem = None;
        if settings.lua_editor.LuaEditor_TimeAct_Effects && source.fx {
            let words = cx.shared().get::<Localization>();
            let resolver =
                Resolver { tables: &tables, words: &words, name, variation, game: project.descriptor.project_type };
            let ids = resolver.collect(&data, &settings.lua_editor);
            if !ids.is_empty() {
                cx.check()?;
                match Library::load(cx, stage, assets, &ids) {
                    Ok(built) => library = Some(built),
                    Err(error) => {
                        cx.check()?;
                        problem = Some(error.message);
                    }
                }
            }
        }
        Ok(Self { source, data, tables, library, problem })
    }

    pub fn matches(&self, p: &Project) -> bool {
        let settings = p.shared.get::<Settings>();
        self.source == Sources::of(p, &settings, &Floors::of(p))
            && self.data.matches(p)
            && self.library.as_ref().is_none_or(|lib| lib.is_current(p))
    }
}

pub(super) struct Frame<'a> {
    pub body: &'a Body,
    pub target: Vector3,
    pub variation: Option<i32>,
    pub game: ProjectType,
    pub settings: &'a Settings,
    pub words: &'a Localization,
}

struct Play {
    clip: Playing,
    base: f32,
    sequence: Option<Arc<Sequence>>,
    fired: usize,
}

struct Active {
    label: String,
    endurance: f32,
    until: f32,
}

struct Anchor {
    spawn: Spawn,
    start: f32,
    end: Option<f32>,
    seed: u32,
    world: Matrix4x4,
    current: bool,
}

impl Anchor {
    fn at(body: &Body, spawn: Spawn) -> Matrix4x4 {
        let world = body.dummy(spawn.dummy).unwrap_or_else(|| Matrix4x4::from_translation(body.center()));
        if spawn.ignore_angle {
            Matrix4x4::from_translation(world.translation())
        } else {
            world
        }
    }
}

#[derive(Default)]
pub(super) struct Time {
    pub now: f32,
    pub prepared: Prepared,
    current: Option<Play>,
    specials: BTreeMap<i32, Active>,
    pub activated: Vec<i32>,
    anchors: Vec<Anchor>,
    bullets: VecDeque<Bullet>,
    next_bullet: u32,
    pub log: VecDeque<Log>,
    pub log_revision: u32,
    pub effect_count: usize,
}

impl Time {
    pub fn special_count(&self) -> usize {
        self.specials.len()
    }
    pub fn has(&self, id: i32) -> bool {
        self.specials.get(&id).is_some_and(|effect| effect.until >= self.now)
    }

    pub fn reset(&mut self) {
        self.current = None;
        self.effect_count = 0;
        self.prepared = Prepared::default();
        self.anchors.clear();
        self.bullets.clear();
        self.specials.clear();
        self.activated.clear();
    }

    pub fn clear_log(&mut self) {
        self.log.clear();
        self.log_revision = self.log_revision.wrapping_add(1);
    }

    fn matching(&self, current: Option<Playing>) -> Option<&Play> {
        self.current.as_ref().filter(|p| current.is_some_and(|c| c.id == p.clip.id))
    }

    pub fn turn(&self, current: Option<Playing>) -> ClipTurn {
        let Some(play) = self.matching(current) else {
            return ClipTurn::Pending;
        };
        play.sequence.as_ref().map_or(ClipTurn::Face, |seq| seq.turn(play.clip.time))
    }

    // An interrupt can replace the clip after this frame's events have fired.
    // Defer committing the blend duration until we know the new clip's events.
    pub fn blend(&self, current: Option<Playing>) -> Option<Option<f32>> {
        self.matching(current).map(|play| play.sequence.as_ref().and_then(|seq| seq.blend))
    }

    pub fn masks(&self) -> [Option<bool>; 32] {
        self.current.as_ref().and_then(|p| p.sequence.as_ref().map(|seq| seq.masks(p.clip.time))).unwrap_or([None; 32])
    }

    fn end(&mut self) {
        if self.current.take().is_some() {
            for anchor in self.anchors.iter_mut().filter(|cue| cue.current) {
                if !anchor.spawn.one_shot {
                    anchor.end = Some(anchor.end.unwrap_or(f32::MAX).min(self.now).max(anchor.start));
                }
                anchor.current = false;
            }
        }
    }

    pub fn update(&mut self, dt: f32, frame: Option<Frame<'_>>) {
        self.now += dt;
        let Some(frame) = frame else {
            self.end();
            self.specials.retain(|_, active| active.until >= self.now);
            return;
        };
        let Some(clip) = frame.body.current() else {
            self.end();
            self.age(&frame);
            return;
        };
        if self.current.as_ref().is_none_or(|p| p.clip.id != clip.id || clip.time + 1e-3 < p.clip.time) {
            self.end();
        }
        let mut play = self.current.take().unwrap_or_else(|| Play {
            clip,
            base: self.now - clip.time,
            sequence: self.prepared.data.sequences.get(&clip.id).cloned(),
            fired: 0,
        });
        play.clip = clip;
        if let Some(seq) = &play.sequence {
            for (i, event) in seq.events.iter().enumerate().skip(play.fired) {
                if event.start > clip.time + 1e-4 {
                    break;
                }
                self.fire(&frame, &play, event);
                play.fired = i + 1;
            }
            for event in &seq.events[..play.fired] {
                if let Kind::Special(id) = event.kind {
                    if clip.time >= event.start && clip.time < event.end {
                        self.special(frame.words, clip, event, id);
                    }
                }
            }
        }
        self.current = Some(play);
        self.age(&frame);
    }

    fn age(&mut self, frame: &Frame) {
        self.specials.retain(|_, active| active.until >= self.now);
        let cfg = &frame.settings.lua_editor;
        self.anchors.retain_mut(|anchor| {
            if !cfg.LuaEditor_TimeAct_Effects
                || !cfg.LuaEditor_Display_Tae_Effects
                || self.now > anchor.end.map_or(anchor.start + LINGER * 3.0, |end| end + LINGER)
            {
                return false;
            }
            if anchor.spawn.follows {
                anchor.world = Anchor::at(frame.body, anchor.spawn);
            }
            true
        });
        self.bullets.retain_mut(|bullet| {
            bullet.shots.retain(|s| {
                self.now <= bullet.start + s.end + LINGER
                    && cfg.LuaEditor_TimeAct_Effects
                    && if s.is_hit() { cfg.LuaEditor_Display_Hit_Effects } else { cfg.LuaEditor_Display_Bullet_Effects }
            });
            !bullet.shots.is_empty() || self.now <= bullet.start + bullet.result.duration + 1.0
        });
    }

    fn add(&mut self, clip: Playing, event: &Notice, kind: Category, detail: String) {
        if self.log.len() == MAX_LOG {
            self.log.pop_front();
        }
        self.log.push_back(Log {
            scene: self.now,
            animation: data::animation_name(clip.id),
            time: event.start,
            kind,
            name: event.name.clone(),
            detail,
        });
        self.log_revision = self.log_revision.wrapping_add(1);
    }

    fn special(&mut self, words: &Localization, clip: Playing, event: &Notice, id: i32) {
        if !self.specials.contains_key(&id) {
            let (label, endurance) = self.prepared.tables.special(id);
            let life = if endurance < 0.0 {
                words.get("LUA_TAE_SpEffect_Permanent").to_owned()
            } else {
                words.format("LUA_TAE_SpEffect_Endurance", &[&format!("{endurance:.2}")])
            };
            self.activated.push(id);
            self.add(clip, event, Category::SpEffect, words.format("LUA_TAE_SpEffect", &[&label, &life]));
            self.specials.insert(id, Active { label, endurance, until: 0.0 });
        }
        if let Some(active) = self.specials.get_mut(&id) {
            let until = if active.endurance < 0.0 { f32::INFINITY } else { self.now + active.endurance.max(0.05) };
            active.until = active.until.max(until);
        }
    }

    fn fire(&mut self, frame: &Frame, play: &Play, event: &Notice) {
        let cfg = &frame.settings.lua_editor;
        let words = frame.words;
        let clip = play.clip;
        match event.kind {
            Kind::Special(id) => self.special(words, clip, event, id),
            Kind::Bullet(fire) => {
                if !cfg.LuaEditor_TimeAct_Bullets {
                    return;
                }
                let resolver = Resolver {
                    tables: &self.prepared.tables,
                    words,
                    name: &frame.body.character.name,
                    variation: frame.variation,
                    game: frame.game,
                };
                let launch = Launch {
                    body: frame.body,
                    target: frame.target,
                    time: self.now,
                    duration: clip.duration,
                    settings: frame.settings,
                };
                match resolver.fire(event, fire, launch) {
                    Ok((mut bullet, text)) => {
                        self.next_bullet = self.next_bullet.wrapping_add(1);
                        for shot in &mut bullet.shots {
                            shot.seed ^= self.next_bullet.rotate_left(13) & !1;
                        }
                        self.bullets.push_back(bullet);
                        self.add(clip, event, Category::Bullet, text);
                    }
                    Err(text) => self.add(clip, event, Category::Problem, text),
                }
            }
            Kind::Effect(spawn) => {
                let found = spawn.dummy < 0 || frame.body.dummy(spawn.dummy).is_some();
                if cfg.LuaEditor_TimeAct_Effects && cfg.LuaEditor_Display_Tae_Effects && self.prepared.source.fx {
                    let start = play.base + spawn.start;
                    let end = spawn.end.map(|end| play.base + end);
                    let seed = spawn.seed;
                    self.anchors.push(Anchor {
                        spawn,
                        start,
                        end,
                        seed: seed | 1,
                        world: Anchor::at(frame.body, spawn),
                        current: true,
                    });
                }
                let life = if spawn.one_shot {
                    words.get("LUA_TAE_Life_OneShot").to_owned()
                } else if event.end == f32::MAX {
                    words.get("LUA_TAE_Life_Clip").to_owned()
                } else {
                    words.format("LUA_TAE_Life_Seconds", &[&format!("{:.2}", (event.end - event.start).max(0.0))])
                };
                let place = bullets::location(words, spawn.dummy, found);
                let mut text = words.format("LUA_TAE_Effect", &[&spawn.id, &place, &life]);
                if !self.prepared.source.fx {
                    text.push_str(&format!("  {}", words.get("LUA_TAE_Effect_No_Bank")));
                } else if self.prepared.library.as_ref().is_some_and(|lib| lib.effect(spawn.id).is_none()) {
                    text.push_str(&format!("  {}", words.get("LUA_TAE_Effect_Missing")));
                }
                self.add(clip, event, if found { Category::Effect } else { Category::Problem }, text);
            }
            _ if cfg.LuaEditor_TimeAct_Log_All_Events => {
                let detail = if matches!(event.kind, Kind::NoTemplate) {
                    words.get("LUA_TAE_No_Template").to_owned()
                } else {
                    event.summary.clone()
                };
                self.add(clip, event, Category::Event, detail);
            }
            _ => {}
        }
    }

    pub fn lines(&self, cfg: &LuaEditorSettings, mut append: impl FnMut(Lines, &Matrix4x4)) {
        for bullet in &self.bullets {
            bullet.draw(self.now, cfg, &mut append);
        }
    }

    pub fn draw(&self, player: &mut Player, eye: Vector3, forward: Vector3) -> Result<usize> {
        let Some(library) = &self.prepared.library else {
            player.clear();
            return Ok(0);
        };
        let anchors = self.anchors.iter().map(|a| move |_| a.world).collect::<Vec<_>>();
        let paths = self
            .bullets
            .iter()
            .flat_map(|bullet| {
                bullet.shots.iter().map(move |shot| {
                    let world = move |time| shot.world_at(&bullet.result, time - bullet.start) * bullet.anchor;
                    (shot, bullet.start, world)
                })
            })
            .collect::<Vec<_>>();
        let cues = self
            .anchors
            .iter()
            .zip(&anchors)
            .map(|(anchor, world)| Cue {
                id: anchor.spawn.id,
                seed: anchor.seed,
                start: anchor.start,
                end: anchor.end,
                world_at: world,
            })
            .chain(paths.iter().map(|(shot, start, path)| Cue {
                id: shot.id,
                seed: shot.seed,
                start: start + shot.start,
                end: Some(start + shot.end),
                world_at: path,
            }))
            .collect::<Vec<_>>();
        Ok(player.frame(library, &cues, self.now, eye, forward)?.active)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacing_the_clip_in_an_interrupt_defers_the_blend_decision() {
        let clip = Playing { id: 100, time: 0.1, duration: 1. };
        let time = Time { current: Some(Play { clip, base: 0., sequence: None, fired: 0 }), ..Time::default() };
        assert_eq!(time.blend(Some(clip)), Some(None));
        assert_eq!(time.blend(Some(Playing { id: 101, ..clip })), None);
        assert_eq!(time.blend(None), None);
    }
}
