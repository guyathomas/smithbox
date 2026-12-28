//! Event markers are all resolved on a worker. A running clip keeps these
//! results until its source, equipment, params or simulation options change.

use super::{behavior, Event};
use crate::tae_data::{SimulationRole as Role, TimeActDef};
use ed_param::bank::{ParamBanks, ParamDoc};
use ed_preview::composition::{is_composite, Appearance, FieldRow, Hand};
use ed_projectile::projectile_sim::{cast_bullets, ParamRow, ProjectileParams};
use sb_contract::{DocId, Project, ProjectType};
use sb_project::project_model::AliasType;
use sb_settings::{settings::TimeActEditorSettings as Options, Localization};
use std::collections::BTreeMap;

mod attack;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Effect,
    Sound,
    Attack,
    Throw,
    Bullet,
    Magic,
}

#[derive(Debug)]
pub struct Shape {
    pub dummy: i32,
    pub end: i32,
    pub radius: f32,
    pub weapon: Option<usize>,
}

#[derive(Debug)]
pub struct Throw {
    pub row: i32,
    pub distance: f32,
    pub half_angle: f32,
    pub upper: f32,
    pub lower: f32,
    pub base_dummy: i32,
    facing: String,
}

#[derive(Debug)]
pub struct Visual {
    pub kind: Kind,
    pub shapes: Vec<Shape>,
    pub ranges: Vec<Throw>,
    pub status: String,
}

impl Visual {
    fn new(kind: Kind, shapes: Vec<Shape>, status: String) -> Self {
        Self { kind, shapes, ranges: vec![], status }
    }
}

const TABLES: [&str; 9] = [
    "NpcParam",
    "BehaviorParam",
    "BehaviorParam_PC",
    "AtkParam_Pc",
    "AtkParam_Npc",
    "EquipParamWeapon",
    "ThrowParam",
    "Bullet",
    "BulletParam",
];

#[derive(Default, Clone)]
pub struct Params {
    tables: BTreeMap<&'static str, ParamDoc>,
    spells: Option<ParamDoc>,
    loaded: bool,
}

impl Params {
    pub fn of(project: &Project) -> Self {
        let Ok(banks) = project.parts.get::<ParamBanks>() else { return Self::default() };
        let bank = &banks.primary;
        let tables = TABLES.into_iter().filter_map(|name| Some((name, bank.get(name)?.clone()))).collect();
        let spells = ProjectileParams::new(bank, false).spells().cloned();
        Self { tables, spells, loaded: true }
    }

    pub fn versions(&self) -> Vec<(DocId, u64)> {
        self.tables.values().chain(self.spells.iter()).map(|doc| (doc.id, doc.changes())).collect()
    }

    pub fn magic(&self, words: &Localization, id: i32, charged: bool) -> String {
        let Some(spells) = &self.spells else {
            return words.get("TAE_EventDisplay_Magic_No_Param").to_owned();
        };
        if id < 0 {
            return words.get("TAE_EventDisplay_Magic_None").to_owned();
        }
        let Some(magic) = ParamRow::with_id(spells, id) else {
            return words.format("TAE_EventDisplay_Magic_No_Row", &[&spells.name, &id]);
        };
        let bullets = cast_bullets(magic, charged);
        let label = match magic.name().filter(|s| !s.is_empty()) {
            Some(name) => format!("{id}: {name}"),
            None => id.to_string(),
        };
        if bullets.is_empty() {
            words.format("TAE_EventDisplay_Magic_No_Bullets", &[&label])
        } else {
            let bullets = bullets.iter().map(i32::to_string).collect::<Vec<_>>().join(", ");
            words.format("TAE_EventDisplay_Magic", &[&label, &bullets])
        }
    }

    fn row(&self, table: &str, id: i32) -> Option<FieldRow<'_>> {
        (id >= 0).then(|| FieldRow::with_id(self.tables.get(table)?, id))?
    }
}

pub struct Resolver<'a> {
    pub words: &'a Localization,
    params: &'a Params,
    name: &'a str,
    appearance: &'a Appearance,
    game: ProjectType,
    player: bool,
    variations: Vec<i32>,
}

impl<'a> Resolver<'a> {
    pub fn new(
        words: &'a Localization,
        params: &'a Params,
        game: ProjectType,
        name: &'a str,
        appearance: &'a Appearance,
    ) -> Self {
        let player = is_composite(name);
        let variations = if player { vec![] } else { behavior::npc_variations(params.tables.get("NpcParam"), name) };
        Self { words, params, game, name, appearance, player, variations }
    }

    fn weapon(&self, hand: Hand) -> Option<usize> {
        self.appearance.parts.iter().position(|p| p.hand == Some(hand))
    }

    fn shape(&self, dummy: i32, end: i32, radius: f32, default: Option<usize>) -> Shape {
        let local = |id: i32| if self.player && id >= 0 { id % 1000 } else { id };
        let weapon = if !self.player || dummy < 0 {
            None
        } else {
            match dummy / 1000 {
                10 => self.weapon(Hand::Right),
                20 => self.weapon(Hand::Left),
                _ => default,
            }
        };
        Shape { dummy: local(dummy), end: local(end), radius, weapon }
    }

    fn behavior(&self, event: &Event, common: bool) -> Result<(FieldRow<'a>, Option<usize>), String> {
        let words = self.words;
        if !self.params.loaded {
            return Err(words.get("TAE_EventDisplay_No_Params").to_owned());
        }
        let judge =
            event.integer("BehaviorJudgeID").ok_or_else(|| words.get("TAE_EventDisplay_No_Judge").to_owned())?;
        let table = if self.player { "BehaviorParam_PC" } else { "BehaviorParam" };
        let mut weapon = None;
        let ids = if common {
            vec![judge]
        } else if self.player {
            let hand = behavior::source_hand(event.integer("PCBehaviorType"), event.integer("Source"));
            weapon = self.weapon(hand);
            let variation = weapon.and_then(|index| {
                let id = self.appearance.parts.get(index)?.weapon?;
                Some(self.params.row("EquipParamWeapon", id)?.int("behaviorVariationId"))
            });
            behavior::player_ids(self.game, judge, variation, false)
        } else {
            if self.variations.is_empty() {
                return Err(words.format("TAE_EventDisplay_No_Npc", &[&self.name]));
            }
            behavior::npc_ids(&self.variations, judge)
        };
        let row = ids.into_iter().find_map(|id| self.params.row(table, id)).ok_or_else(|| {
            let key = if self.player && !common && weapon.is_none() {
                "TAE_EventDisplay_No_Weapon"
            } else {
                "TAE_EventDisplay_No_Behavior"
            };
            words.format(key, &[&judge])
        })?;
        Ok((row, weapon))
    }

    fn bullet(&self, event: &Event, row: FieldRow, weapon: Option<usize>) -> Result<Visual, String> {
        let words = self.words;
        if row.int("refType") != 1 {
            return Err(words.format("TAE_EventDisplay_Not_A_Bullet", &[&row.id()]));
        }
        let id = row.int("refId");
        let bullet = self
            .params
            .row("Bullet", id)
            .or_else(|| self.params.row("BulletParam", id))
            .ok_or_else(|| words.format("TAE_EventDisplay_No_Bullet_Row", &[&id]))?;
        let mut radius = bullet.float("hitRadius");
        if !(radius.is_finite() && radius > 0.) {
            radius = self.attack_row(bullet.int("atkId_Bullet")).map_or(0., |a| a.float("hit0_Radius"));
        }
        if !(radius.is_finite() && radius > 0.) {
            radius = 0.1
        }
        let shape = self.shape(event.integer("DummyPolyID").unwrap_or(-1), -1, radius, weapon);
        Ok(Visual::new(Kind::Bullet, vec![shape], words.format("TAE_EventDisplay_Bullet", &[&row.id(), &id])))
    }

    fn marker(&self, event: &Event, kind: Kind, options: &Options) -> Visual {
        let magic = kind == Kind::Magic;
        let mut dummy = event.integer("DummyPolyID");
        let mut end = -1;
        if !magic {
            dummy = dummy.or_else(|| event.integer("DummyPolyBladeBaseID"));
            end = event.integer("DummyPolyBladeTipID").unwrap_or(-1);
        }
        let dummy = dummy.unwrap_or(-1);
        let radius = match kind {
            Kind::Sound => 0.18,
            Kind::Magic => 0.12,
            _ => 0.1,
        };
        let shape = self.shape(dummy, end, radius, None);
        let key = if dummy < 0 { "TAE_EventDisplay_On_Body" } else { "TAE_EventDisplay_On_Dummy" };
        let mut status = self.words.format(key, &[&dummy]);
        if magic {
            status.push('\n');
            status.push_str(&self.params.magic(
                self.words,
                options.TimeActEditor_Cast_Magic_ID,
                options.TimeActEditor_Cast_Magic_Charged,
            ));
        }
        Visual::new(kind, vec![shape], status)
    }

    pub fn resolve(&self, event: &Event, def: &TimeActDef, options: &Options) -> Option<Visual> {
        let template = def.event(event.kind)?;
        let kind = match event.simulation.role {
            Role::Attack => Kind::Attack,
            Role::Throw => Kind::Throw,
            Role::Bullet => Kind::Bullet,
            Role::CastMagic => Kind::Magic,
            _ => {
                let name = template.name.to_ascii_lowercase();
                let alias = |a| def.alias_parameter(event.kind, a).is_some();
                if alias(AliasType::Particles) || name.contains("ffx") {
                    Kind::Effect
                } else if alias(AliasType::Sounds) || name.contains("playsound") {
                    Kind::Sound
                } else {
                    return None;
                }
            }
        };
        if matches!(kind, Kind::Magic | Kind::Effect | Kind::Sound) {
            return Some(self.marker(event, kind, options));
        }
        let common = def.field(event.kind, "BehaviorJudgeID").is_some_and(|f| f.behavior_ref == "Common");
        let result = self.behavior(event, common).and_then(|(row, weapon)| {
            if kind == Kind::Bullet {
                self.bullet(event, row, weapon)
            } else {
                self.attack(kind, row, weapon)
            }
        });
        Some(result.unwrap_or_else(|reason| Visual::new(kind, vec![], reason)))
    }
}
