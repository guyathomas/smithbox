use std::collections::{HashMap, HashSet};

use ed_param::bank::{ParamBanks, ParamDoc};
use sb_params::Value;

use super::message::LuaSimMessage;
use super::world::LuaNpcState;

const NPC_PARAM: &str = "NpcParam";
pub(crate) const NPC_THINK_PARAM: &str = "NpcThinkParam";
const SP_EFFECT_PARAM: &str = "SpEffectParam";

const MAX_RESIDENT_SP_EFFECTS: usize = 32;
const MASK_COUNT: usize = 32;

/// NpcParam rows are the character's number times one of these, plus a variant (ER 43000000 → c4300, DS3 430000)
const ROW_SCALES: [i32; 3] = [10000, 1000, 100];

/// What a character is drawn and animated with, when an NpcParam row swaps something in: the model shown, the character
/// whose animations (and TAE) it plays, and the character whose textures it wears
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuaModelSource {
    pub model: String,
    pub animations: String,
    pub textures: String,
}

/// The NpcParam row the AI Simulation runs as: its character (from the row ID), the animation offsets it plays with,
/// and its behavior variation. Everything is read by the fields the project's params have, not by game.
/// - Animation offsets: every clip is played at its ID plus an offset when the character has that clip, else the
///   next offset, else the ID as it is. Tried in this order: the animIdOffset of each resident SpEffect (spEffectID0..)
///   that has one (−1 and 0 are none), then the row's animIdOffset2, then its animIdOffset. The param descriptions say
///   offset 2 falls back on offset 1, and offset 1 on the plain ID; where a SpEffect's offset comes in that order is an
///   assumption (it is tried first, as the more specific state).
/// - Behavior variation: the row's behaviorVariationId picks its own BehaviorParam rows for bullet events.
///
/// It is what the row said when it was read. Read it again after the params were edited.
#[derive(Debug, Clone, PartialEq)]
pub struct LuaNpc {
    /// The row in the project's NpcParam
    pub row: u32,
    /// Its ID, and its name if it has one
    pub label: String,
    pub character: String,

    /// The offsets to try, best first, each with where it came from
    pub animation_offsets: Vec<(i32, LuaSimMessage)>,
    pub behavior_variation: Option<i32>,

    /// The NpcThinkParam row (GetExcelParam's answers): the one of the same ID, else the goal's first user
    pub think_row: Option<u32>,

    /// The SpEffects resident on the character (spEffectID0..), each with its slot
    pub resident_sp_effects: Vec<(i32, String)>,

    /// The map capsule radius (hitRadius), when the row has the field
    pub map_hit_radius: Option<f64>,

    /// The mask groups of the model the row shows; `None` when the row has no mask fields
    pub masks: Option<[bool; MASK_COUNT]>,

    /// What the row swaps in (normalChangeModelId, normalChangeAnimChrId, normalChangeTexChrId); `None` for nothing
    pub source: Option<LuaModelSource>,

    /// How fast the character turns on its own, in degrees a second (turnVellocity), when set above 0
    pub turn_velocity: Option<f32>,
}

impl LuaNpc {
    /// A row of the project's NpcParam (its id in the param editor) as the simulation uses it, or `None` if its ID names
    /// no character of the project. `characters` are the names of all there are (c4300). The battle goal being simulated is
    /// `goal`: its first NpcThinkParam user is the think row when none shares the NpcParam row's ID.
    pub fn read(banks: &ParamBanks, row: u32, characters: &HashSet<String>, goal: Option<i32>) -> Option<Self> {
        let param = banks.primary.get(NPC_PARAM)?;
        let index = param.index(row)?;
        let fields = Fields { param, index };
        let data = param.param().rows().get(index)?;
        let character = Self::character_of(data.id, characters)?;

        // Resident SpEffects (spEffectID0..31): the slots the row has, set above 0
        let slots = (0..MAX_RESIDENT_SP_EFFECTS).map(|slot| format!("spEffectID{slot}"));
        let ids = slots.map_while(|slot| Some((fields.int(&slot)?, slot)));
        let resident_sp_effects: Vec<_> = ids.filter(|&(id, _)| id > 0).collect();

        // The resident SpEffects' offsets first
        let mut animation_offsets = Vec::new();
        for (id, slot) in &resident_sp_effects {
            let effects = banks.primary.get(SP_EFFECT_PARAM);
            let effect = effects.and_then(|param| Some(Fields { param, index: param.rows_with_id(*id).next()? }));
            if let Some(offset) = effect.and_then(|effect| effect.int("animIdOffset")).filter(|&offset| offset > 0) {
                animation_offsets.push((offset, LuaSimMessage::OffsetSpEffect { id: *id, slot: slot.clone() }));
            }
        }
        for field in ["animIdOffset2", "animIdOffset"] {
            if let Some(offset) = fields.int(field).filter(|&offset| offset > 0) {
                animation_offsets.push((offset, LuaSimMessage::OffsetField(field)));
            }
        }

        // The model masks (modelDispMask0..31: 1 shows a mask group), as the Map Editor applies them to a placed enemy
        let mask = |group: usize| fields.int(&format!("modelDispMask{group}")).map(|mask| mask != 0);
        let masks = mask(0).map(|_| {
            let mut masks = [false; MASK_COUNT];
            let set = (0..MASK_COUNT).map_while(mask);
            masks.iter_mut().zip(set).for_each(|(mask, is_shown)| *mask = is_shown);
            masks
        });

        // What the row swaps in: another model, another character's animations, another character's textures
        let replacement = |field: &str| {
            let id = fields.int(field).filter(|id| (1..=9999).contains(id))?;
            Some(format!("c{id:04}")).filter(|other| characters.contains(other))
        };
        let model = replacement("normalChangeModelId").unwrap_or_else(|| character.clone());
        let animations = replacement("normalChangeAnimChrId").unwrap_or_else(|| model.clone());
        let textures = replacement("normalChangeTexChrId").unwrap_or_else(|| model.clone());
        let is_swapped = model != character || animations != model || textures != model;

        let think_row = banks.primary.get(NPC_THINK_PARAM).and_then(|think| {
            let first = |id: i32| think.rows_with_id(id).next().map(|index| think.row_uid(index));
            first(data.id).or_else(|| first(users_of(banks, goal?).first()?.0))
        });

        Some(Self {
            row,
            label: match data.name.as_deref() {
                None | Some("") => data.id.to_string(),
                Some(name) => format!("{} {name}", data.id),
            },
            character,
            animation_offsets,
            behavior_variation: fields.int("behaviorVariationId"),
            think_row,
            resident_sp_effects,
            map_hit_radius: fields.float("hitRadius").map(f64::from),
            masks,
            source: is_swapped.then_some(LuaModelSource { model, animations, textures }),
            turn_velocity: fields.float("turnVellocity").filter(|&turn| turn > 0.0),
        })
    }

    /// The character of an NpcParam row ID: its number at the first scale that names a known one
    pub fn character_of(row_id: i32, characters: &HashSet<String>) -> Option<String> {
        ROW_SCALES.iter().find_map(|scale| {
            let number = row_id / scale;
            Some(format!("c{number}")).filter(|name| (1000..=9999).contains(&number) && characters.contains(name))
        })
    }

    pub fn has_resident_sp_effect(&self, id: i32) -> bool {
        self.resident_sp_effects.iter().any(|&(resident, _)| resident == id)
    }

    /// A field of the NpcThinkParam row as a number (what GetExcelParam gives)
    pub fn think_param(&self, banks: &ParamBanks, field: &str) -> Option<f64> {
        read_field(banks, self.think_row?, field)
    }

    /// The IDs to try for a clip, best first: with each offset, then as it is
    pub fn candidates(&self, id: i64) -> Vec<i64> {
        let offsets = self.animation_offsets.iter().map(|&(offset, _)| offset).chain([0]);
        offsets.map(|offset| id.wrapping_add(offset.into())).collect()
    }

    /// The rows a battle goal's character runs as, best first: those whose ID is an NpcThinkParam row that uses the
    /// goal (NpcThinkParam and NpcParam rows usually share IDs), then the rest of the character's rows
    pub fn rows_for_goal(
        banks: &ParamBanks,
        goal: Option<i32>,
        character: Option<&str>,
        characters: &HashSet<String>,
    ) -> Vec<u32> {
        let Some(param) = banks.primary.get(NPC_PARAM) else { return Vec::new() };
        let users = goal.map(|goal| users_of(banks, goal)).unwrap_or_default();
        let users: HashSet<i32> = users.into_iter().map(|(id, _)| id).collect();

        let is_own = |id: i32| {
            id > 0 && character.is_none_or(|name| Self::character_of(id, characters).as_deref() == Some(name))
        };
        let rows = param.param().rows().iter().zip(param.rows());
        let mut own: Vec<(bool, i32, u32)> =
            rows.filter(|(row, _)| is_own(row.id)).map(|(row, &uid)| (!users.contains(&row.id), row.id, uid)).collect();
        own.sort_by_key(|&(is_other, id, _)| (is_other, id));
        own.into_iter().filter(|&(is_other, ..)| !is_other || character.is_some()).map(|(.., uid)| uid).collect()
    }
}

/// The NpcThinkParam rows, by ID and name, whose logicId or battleGoalID is this goal ID (a binder's number). Empty when
/// the project has no such param or fields (the lookup is driven by the fields, not by game). `LuaData.UsersOf` in the C#.
pub fn users_of(banks: &ParamBanks, goal: i32) -> Vec<(i32, String)> {
    all_users(banks).remove(&goal).unwrap_or_default()
}

/// The same for each goal ID that a row uses.
pub fn all_users(banks: &ParamBanks) -> HashMap<i32, Vec<(i32, String)>> {
    let mut users: HashMap<i32, Vec<(i32, String)>> = HashMap::new();
    let Some(param) = banks.primary.get(NPC_THINK_PARAM) else { return users };
    let columns = ["logicId", "battleGoalID"].map(|field| param.param().column(field));
    let mut seen = HashSet::new();
    for (index, row) in param.param().rows().iter().enumerate() {
        let values = columns.iter().flatten().filter_map(|column| param.param().value(index, column).ok());
        for goal in values.filter_map(|value| value.to_i32().ok()).filter(|goal| *goal > 0) {
            if seen.insert((goal, row.id)) {
                users.entry(goal).or_default().push((row.id, row.name.clone().unwrap_or_default()));
            }
        }
    }
    users
}

/// A field of a row of the project's params as a number, or `None` without the row or the field (`LuaNpc.ReadField`)
pub fn read_field(banks: &ParamBanks, row: u32, field: &str) -> Option<f64> {
    let (param, index) = banks.find(row)?;
    param.param().value(index, param.param().column(field)?).ok()?.to_f64().ok()
}

/// Looks up the fields of a row. Their names differ in case between the games (NpcPlayerSex and npcPlayerSex).
struct Fields<'a> {
    param: &'a ParamDoc,
    index: usize,
}

impl Fields<'_> {
    fn value(&self, name: &str) -> Option<Value> {
        let param = self.param.param();
        let is_it = |column| param.field(column).is_some_and(|field| field.internal_name.eq_ignore_ascii_case(name));
        param.value(self.index, param.columns().iter().find(|column| is_it(column))?).ok()
    }

    /// 0 for a field that isn't a number
    fn int(&self, name: &str) -> Option<i32> {
        Some(self.value(name)?.to_i32().unwrap_or(0))
    }

    /// 0 for a field that isn't a number
    fn float(&self, name: &str) -> Option<f32> {
        Some(self.value(name)?.to_f32().unwrap_or(0.0))
    }
}

/// What the rows alone say about a character. In a scene there is more to it: SpEffects its TAE put on, and what the target
/// does.
#[derive(Clone, Copy)]
pub struct LuaNpcRows<'a> {
    pub npc: &'a LuaNpc,
    pub banks: &'a ParamBanks,
}

impl LuaNpcState for LuaNpcRows<'_> {
    fn map_hit_radius(&self) -> Option<f64> {
        self.npc.map_hit_radius
    }

    fn has_sp_effect(&self, id: i32) -> bool {
        self.npc.has_resident_sp_effect(id)
    }

    fn think_param(&self, field: &str) -> Option<f64> {
        self.npc.think_param(self.banks, field)
    }

    fn target_has_sp_effect(&self, _id: i32) -> bool {
        false
    }

    fn is_target_guarding(&self) -> Option<bool> {
        None
    }

    fn team_role(&self) -> Option<f64> {
        None
    }
}
