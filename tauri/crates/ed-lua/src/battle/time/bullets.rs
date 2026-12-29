//! A bullet event names a behavior judge. Resolve it with the chosen
//! NpcParam variant first. The Projectile Editor owns the simulation,
//! child emitter rules, trajectory drawing and effect orientation.
use super::super::{behavior, character::Body, geometry::yaw, player::Motion};
use super::data::{Fire, Kind, Notice, Timelines};
use ed_param::bank::{ParamBanks, ParamDoc};
use ed_preview::composition::is_composite;
use ed_projectile::projectile_sim::{
    child_bullets, flight_effect, hit_effect, run, AttackDefinition, BulletDefinition, ParamRow, SimulationResult,
    SimulationSettings,
};
use ed_projectile::viewport::{self, shots, Shot};
use sb_contract::{DocId, Project, ProjectType};
use sb_io::{Matrix4x4, Vector3};
use sb_render::debug_primitives::Lines;
use sb_settings::{
    settings::{CastOrientation, TargetMotion},
    Localization, LuaEditorSettings, Settings,
};
use std::collections::{BTreeMap, BTreeSet, HashSet};

const USED: [&str; 8] = [
    "BehaviorParam",
    "BehaviorParam_PC",
    "Bullet",
    "BulletParam",
    "AtkParam_Npc",
    "AtkParam_Pc",
    "SpEffectParam",
    "NpcParam",
];

#[derive(Clone, Default)]
pub(in crate::battle) struct Tables {
    docs: BTreeMap<&'static str, ParamDoc>,
    variations: Vec<i32>,
    loaded: bool,
}

impl Tables {
    pub fn of(project: &Project, name: &str) -> Self {
        let Ok(banks) = project.parts.get::<ParamBanks>() else { return Self::default() };
        let get = |name| banks.primary.get(name);
        let docs = USED.into_iter().filter_map(|name| Some((name, get(name)?.clone()))).collect();
        Self { docs, variations: behavior::npc_variations(get("NpcParam"), name), loaded: true }
    }

    pub fn versions(project: &Project) -> Vec<(DocId, u64)> {
        let Ok(banks) = project.parts.get::<ParamBanks>() else { return vec![] };
        USED.into_iter().filter_map(|name| banks.primary.get(name)).map(|d| (d.id, d.changes())).collect()
    }

    pub fn special(&self, id: i32) -> (String, f32) {
        self.row("SpEffectParam", id)
            .map_or_else(|| (id.to_string(), 0.0), |row| (label(row), row.float(0.0, &["effectEndurance"])))
    }

    fn row(&self, table: &str, id: i32) -> Option<ParamRow<'_>> {
        ParamRow::with_id(self.docs.get(table)?, id)
    }

    fn bullet(&self, id: i32) -> Option<ParamRow<'_>> {
        let doc = self.docs.get("Bullet").or_else(|| self.docs.get("BulletParam"))?;
        ParamRow::with_id(doc, id)
    }

    fn attack(&self, id: i32) -> Option<AttackDefinition> {
        self.row("AtkParam_Npc", id).or_else(|| self.row("AtkParam_Pc", id)).map(AttackDefinition::of)
    }
}

fn label(row: ParamRow) -> String {
    row.name().filter(|s| !s.is_empty()).map_or_else(|| row.id().to_string(), |name| format!("{} {name}", row.id()))
}

pub(in crate::battle) struct Resolver<'a> {
    pub tables: &'a Tables,
    pub words: &'a Localization,
    pub game: ProjectType,
    pub name: &'a str,
    pub variation: Option<i32>,
}

impl Resolver<'_> {
    fn resolve(&self, event: Fire) -> Result<(i32, ParamRow<'_>), String> {
        let words = self.words;
        let tables = self.tables;
        if !tables.loaded {
            return Err(words.get("LUA_TAE_Bullet_No_Params").to_owned());
        }
        let judge = event.judge.ok_or_else(|| words.get("LUA_TAE_Bullet_No_Judge").to_owned())?;
        let player = is_composite(self.name);
        let table = if player { "BehaviorParam_PC" } else { "BehaviorParam" };
        let ids = if event.common {
            vec![judge]
        } else if player {
            behavior::player_ids(self.game, judge, None, true)
        } else {
            behavior::npc_ids(&tables.variations, judge)
        };
        let own = self.variation.filter(|_| !event.common).and_then(|v| {
            let id = 200_000_000i32.wrapping_add(v.wrapping_mul(1000)).wrapping_add(judge);
            tables.row("BehaviorParam", id)
        });
        let mut rows = own.into_iter().chain(ids.into_iter().filter_map(|id| tables.row(table, id))).peekable();
        let first = rows.peek().ok_or_else(|| words.format("LUA_TAE_Bullet_No_Behavior", &[&judge, &self.name]))?.id();
        let row = rows
            .find(|row| row.int(0, &["refType"]) == 1)
            .ok_or_else(|| words.format("LUA_TAE_Bullet_Not_Bullet", &[&first]))?;
        let id = row.int(0, &["refId"]);
        let bullet = tables.bullet(id).ok_or_else(|| words.format("LUA_TAE_Bullet_No_Row", &[&row.id(), &id]))?;
        Ok((row.id(), bullet))
    }

    /// Gather the effects for this actor before play. Multiple roots can
    /// share emitters and a child can point back to its own parent.
    pub fn collect(&self, data: &Timelines, cfg: &LuaEditorSettings) -> Vec<i32> {
        let mut ids = BTreeSet::new();
        let mut children = vec![];
        for sequence in data.sequences.values() {
            for event in &sequence.events {
                match event.kind {
                    Kind::Effect(spawn) if cfg.LuaEditor_Display_Tae_Effects => {
                        ids.insert(spawn.id);
                    }
                    Kind::Bullet(fire)
                        if cfg.LuaEditor_TimeAct_Bullets
                            && (cfg.LuaEditor_Display_Bullet_Effects || cfg.LuaEditor_Display_Hit_Effects) =>
                    {
                        if let Ok((_, row)) = self.resolve(fire) {
                            children.push(row.id());
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut seen = HashSet::new();
        while let Some(id) = children.pop() {
            if !seen.insert(id) {
                continue;
            }
            let Some(row) = self.tables.bullet(id) else { continue };
            if cfg.LuaEditor_Display_Bullet_Effects && flight_effect(row) > 0 {
                ids.insert(flight_effect(row));
            }
            if cfg.LuaEditor_Display_Hit_Effects && hit_effect(row) > 0 {
                ids.insert(hit_effect(row));
            }
            children.extend(child_bullets(row).into_iter().map(|(_, child)| child));
        }
        ids.into_iter().collect()
    }

    pub fn fire(&self, event: &Notice, fire: Fire, launch: Launch) -> Result<(Bullet, String), String> {
        let Launch { body, target, time, duration, settings } = launch;
        let (behavior, row) = self.resolve(fire)?;
        let origin = body.dummy(fire.dummy);
        let from = origin.map_or_else(|| body.center(), |m| m.translation());
        let pose = body.pose();
        let anchor = Matrix4x4::from_rotation_y(yaw(pose.front))
            * Matrix4x4::from_translation(Vector3::new(from.x, pose.feet.y, from.z));
        let local = anchor.invert().ok_or_else(|| self.words.format("LUA_TAE_Bullet_Failed", &[&row.id()]))?;
        let end = event.end.min(duration.max(event.start));
        let setup = SimulationSettings {
            orientation: CastOrientation::Forward,
            launch_height: (from.y - pose.feet.y).max(0.0),
            simulate_wall: false,
            simulate_target: true,
            target_position: target.transform(&local),
            motion: TargetMotion::Still,
            emitter_duration: (end - event.start).max(0.0),
            ..SimulationSettings::of(&settings.projectile_editor)
        };
        let tables = self.tables;
        let result =
            run(&[row.id()], |id| Some(BulletDefinition::of(tables.bullet(id)?, |id| tables.attack(id))), &setup);
        let cfg = &settings.lua_editor;
        let shots = if cfg.LuaEditor_TimeAct_Effects {
            shots(&result, cfg.LuaEditor_Display_Bullet_Effects, cfg.LuaEditor_Display_Hit_Effects, |id| {
                let row = tables.bullet(id)?;
                Some((flight_effect(row), hit_effect(row)))
            })
        } else {
            vec![]
        };
        let place = location(self.words, fire.dummy, origin.is_some());
        let detail = self.words.format("LUA_TAE_Bullet", &[&behavior, &label(row), &place, &result.tracks.len()]);
        Ok((Bullet { result, shots, anchor, start: time }, detail))
    }
}

pub(super) fn location(words: &Localization, dummy: i32, found: bool) -> String {
    if dummy < 0 {
        words.get("LUA_TAE_On_Body").to_owned()
    } else if !found {
        words.format("LUA_TAE_Dummy_Missing", &[&dummy])
    } else {
        words.format("LUA_TAE_On_Dummy", &[&dummy])
    }
}

pub(super) struct Launch<'a> {
    pub body: &'a Body,
    pub target: Vector3,
    pub time: f32,
    pub duration: f32,
    pub settings: &'a Settings,
}

pub(super) struct Bullet {
    pub result: SimulationResult,
    pub shots: Vec<Shot>,
    pub anchor: Matrix4x4,
    pub start: f32,
}

impl Bullet {
    pub fn draw(&self, now: f32, cfg: &LuaEditorSettings, append: &mut dyn FnMut(Lines, &Matrix4x4)) {
        let time = now - self.start;
        if time > self.result.duration + 1.0 || !cfg.LuaEditor_TimeAct_Bullets {
            return;
        }
        let mut lines = Lines::default();
        if cfg.LuaEditor_Display_Trails {
            viewport::trails(&mut lines, &self.result, time);
        }
        viewport::projectiles(
            &mut lines,
            &self.result,
            time,
            cfg.LuaEditor_Display_Bullets,
            cfg.LuaEditor_Display_Reach,
        );
        if cfg.LuaEditor_Display_Impacts {
            viewport::impacts(&mut lines, &self.result, time);
        }
        append(lines, &self.anchor);
    }
}
