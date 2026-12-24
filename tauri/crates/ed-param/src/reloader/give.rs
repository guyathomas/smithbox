//! Gives items and SpEffects to the player in the running game (`ItemGib.cs`, `ItemGibRelicDesigner.cs`, `SpEffectGib.cs`).

use std::time::Duration;

use sb_contract::{AppError, Result};
use sb_process::game_link::{offset, Code, Game, ThreadOutcome};
use sb_settings::Localization;

use super::calls::{
    give_code, item_table, sp_effect_code, status, GiveCall, GivenItem, Step, DESCRIPTOR, FIRST_DESCRIPTOR,
};
use super::offsets::{Argument, Base, ItemGive, ItemLayout, Place, Prepare, ReloaderOffsets, Slot, SpEffectGive};
use crate::bank::ParamDoc;
use crate::edit_core::ParamField;

const TIMEOUT: Duration = Duration::from_secs(30);
/// Of the memory for an argument, and for the row that a lookup finds.
const SCRATCH: usize = 0x40;
const ROW: usize = 0x20;

/// The upgrades of a weapon that an Ash of War fits on, and of the others.
const MOST_UPGRADES: (i32, i32) = (25, 10);
pub const MOST_ITEMS: i32 = 999;

/// What a view shows, for what is given of it.
#[derive(Debug, Clone)]
pub struct Shown {
    pub doc: ParamDoc,
    pub active: Option<usize>,
    pub rows: Vec<usize>,
}

/// What the user chose for the items.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    pub quantity: i32,
    pub upgrade: i32,
    pub gem: i32,
    pub durability: i32,
    /// The value of a slot by its field, -1 for nothing. The game rolls the others.
    pub slots: Vec<(String, i32)>,
}

/// The items that are given, and what is written into the descriptor of each.
pub type Items = Vec<(GivenItem, Vec<(i32, i32)>)>;

/// What a kind of item can have.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    /// 0 when it has no upgrades.
    pub upgrades: i32,
    pub gem: bool,
    pub durability: bool,
}

/// A field as a whole number. None when the param doesn't have it.
pub fn number(doc: &ParamDoc, row: usize, field: &str) -> Option<i32> {
    let value = ParamField::of(doc.param(), field)?.value(doc.param(), row).ok()?.to_f64().ok()?;
    (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&value).then(|| value.round_ties_even() as i32)
}

impl ReloaderOffsets {
    /// Every place that items can be given with.
    pub fn givers(&self) -> impl Iterator<Item = (&Base, &ItemGive)> {
        self.bases.iter().filter_map(|base| Some((base, base.items.as_ref()?)))
    }

    /// The one for the items of a param.
    pub fn giver(&self, param: &str) -> Option<(&Base, &ItemGive)> {
        self.givers().find(|(base, _)| base.categories.contains_key(param))
    }

    pub fn sp_effects(&self) -> Option<&SpEffectGive> {
        self.bases.iter().find_map(|base| base.sp_effects.as_ref())
    }
}

impl ItemGive {
    /// What is called for the items of a param, if something can be chosen for them.
    pub fn designer(&self, param: &str) -> Option<&Prepare> {
        let has_slots = |prepare: &&Prepare| {
            let names = [&prepare.pool_param, &prepare.pool_field, &prepare.value_param];
            prepare.param == param && !prepare.slots.is_empty() && names.iter().all(|name| !name.is_empty())
        };
        self.prepares.iter().find(has_slots)
    }

    pub fn options(&self, doc: &ParamDoc, row: usize) -> Options {
        let durability = self.layout == ItemLayout::Durability;
        match doc.name.as_str() {
            "EquipParamWeapon" => {
                let takes_gem = number(doc, row, "gemMountType") == Some(2);
                let has_upgrades = number(doc, row, "reinforceShopCategory").is_some_and(|category| category != 0);
                let most = if takes_gem { MOST_UPGRADES.0 } else { MOST_UPGRADES.1 };
                Options {
                    upgrades: if has_upgrades { most } else { 0 },
                    gem: takes_gem && self.layout == ItemLayout::Gem,
                    durability,
                }
            }
            "EquipParamProtector" => Options { durability, ..Options::default() },
            _ => Options::default(),
        }
    }
}

impl Prepare {
    /// The slots that a row has, with the ID of their pool.
    pub fn slots_of<'a>(&'a self, doc: &'a ParamDoc, row: usize) -> impl Iterator<Item = (&'a Slot, i32)> {
        self.slots.iter().filter_map(move |slot| Some((slot, number(doc, row, &slot.field).filter(|pool| *pool > 0)?)))
    }
}

/// Whether all selected rows are given and not only the one whose fields are shown.
pub fn gives_all(param: &str) -> bool {
    !matches!(param, "EquipParamWeapon" | "EquipParamProtector" | "EquipParamCustomWeapon")
}

/// The items that the choices of the user are for. `weapons` are those that a custom weapon is made of.
pub fn items_of(
    base: &Base,
    give: &ItemGive,
    shown: &Shown,
    weapons: Option<&ParamDoc>,
    choices: &Choices,
    words: &Localization,
) -> Result<Items> {
    let doc = &shown.doc;
    let designer = give.designer(&doc.name);
    // They are for the slots of the row that is shown
    let has_choices = designer.is_some() && !choices.slots.is_empty();
    let rows = match gives_all(&doc.name) && !has_choices {
        true => shown.rows.clone(),
        false => shown.active.into_iter().collect(),
    };
    let first = *rows.first().ok_or_else(|| AppError::refused(words.get("PARAM_Tools_ItemGib_No_Rows")))?;
    let options = give.options(doc, first);
    let mut upgrade = choices.upgrade.clamp(0, options.upgrades);
    let mut gem = if options.gem { choices.gem } else { -1 };
    let durability = if options.durability { choices.durability.max(-1) } else { -1 };
    let mut ids: Vec<_> = rows.iter().map(|row| doc.param().rows()[*row].id).collect();
    if doc.name == "EquipParamCustomWeapon" {
        upgrade = number(doc, first, "reinforceLv").unwrap_or(0);
        gem = number(doc, first, "gemId").unwrap_or(-1);
        let id = number(doc, first, "baseWepId").filter(|id| *id >= 0);
        let id = id.ok_or_else(|| AppError::refused(words.get("PARAM_Tools_ItemGib_No_Base_Weapon")))?;
        if weapons.is_none_or(|weapons| weapons.rows_with_id(id).len() == 0) {
            return Err(AppError::not_found(words.format("PARAM_Tools_ItemGib_No_EquipParamWeapon", &[&id])));
        }
        ids = vec![id];
    }
    let category = base.categories.get(&doc.name).copied().unwrap_or_default();
    let item = |(id, row): (i32, usize)| {
        let id = id.wrapping_add(category).wrapping_add(upgrade);
        let chosen = |(slot, _): (&Slot, i32)| {
            let (_, value) = choices.slots.iter().find(|(field, _)| *field == slot.field)?;
            Some((slot.offset, *value))
        };
        let values = designer.map(|designer| designer.slots_of(doc, row).filter_map(chosen).collect());
        (GivenItem { id, quantity: choices.quantity.clamp(1, MOST_ITEMS), durability, gem }, values.unwrap_or_default())
    };
    Ok(ids.into_iter().zip(rows).map(item).collect())
}

/// Finds the addresses for a call.
struct Finder<'a> {
    game: &'a Game,
    /// The version that the offsets are from.
    version: &'a str,
    image: Code,
    words: &'a Localization,
    /// What is said when something isn't there.
    missing: &'a str,
}

impl Finder<'_> {
    fn find(&self, place: &Place) -> Result<u64> {
        if let Some(address) = place.found(self.game, &self.image) {
            return Ok(address);
        }
        let fixed = place.fixed(self.game).ok_or_else(|| AppError::refused(self.words.get(self.missing)))?;
        // In another version there is something else, and calling that crashes the game
        let running = self.game.version();
        if running != self.version {
            let text = self.words.format("PARAM_Tools_ItemGib_Version_Mismatch", &[&running, &self.version]);
            return Err(AppError::refused(text));
        }
        Ok(fixed)
    }
}

fn run(game: &Game, buffers: &sb_process::game_link::Buffers, code: &[u8], words: &Localization) -> Result<()> {
    let address = buffers.allocate(code.len(), true)?;
    game.write(address, code)?;
    match buffers.run_thread(address, TIMEOUT) {
        ThreadOutcome::Finished(_) => Ok(()),
        ThreadOutcome::TimedOut => Err(AppError::refused(words.get("PARAM_Tools_Memory_Timed_Out"))),
        ThreadOutcome::NotStarted(error) => {
            Err(AppError::refused(words.format("PARAM_Tools_Memory_Not_Started", &[&error])))
        }
    }
}

/// A call that hasn't come back still uses what the next one would.
fn check_free(game: &Game, words: &Localization) -> Result<()> {
    match game.process().has_unfinished_thread() {
        true => Err(AppError::refused(words.get("PARAM_Tools_Memory_Timed_Out"))),
        false => Ok(()),
    }
}

/// Gives the items, in several calls when there are more than one takes.
pub fn give_items(
    game: &Game,
    offsets: &ReloaderOffsets,
    give: &ItemGive,
    param: &str,
    items: &Items,
    words: &Localization,
    check: impl Fn() -> Result<()>,
) -> Result<()> {
    check_free(game, words)?;
    let version = &offsets.exe_version;
    let finder = Finder { game, version, image: game.image(), words, missing: "PARAM_Tools_ItemGib_Unresolved" };
    let function = finder.find(&give.function)?;
    let manager = finder.find(&give.manager)?;
    let prepare = give.prepares.iter().find(|prepare| prepare.param == param);
    let prepare = prepare.filter(|_| give.layout == ItemLayout::Descriptor);
    let prepare =
        prepare.map(|prepare| Ok::<_, AppError>((finder.find(&prepare.lookup)?, finder.find(&prepare.prepare)?)));
    let prepare = prepare.transpose()?;
    drop(finder);
    if game.read_pointer(manager).unwrap_or_default() == 0 {
        return Err(AppError::refused(words.get("PARAM_Tools_ItemGib_No_Manager")));
    }

    for batch in items.chunks(give.most) {
        check()?;
        let buffers = game.buffers();
        let put = |bytes: &[u8]| -> Result<u64> {
            let address = buffers.allocate(bytes.len(), false)?;
            game.write(address, bytes)?;
            Ok(address)
        };
        let given: Vec<_> = batch.iter().map(|(item, _)| *item).collect();
        let table = put(&item_table(give, &given))?;
        let status = put(&status(give.layout))?;
        let argument = |argument: &Argument| match argument {
            Argument::Value(value) => Ok(*value),
            Argument::Scratch => {
                let mut block = [0; SCRATCH];
                block[..4].fill(0xFF);
                put(&block).map(u64::cast_signed)
            }
        };
        let r9 = argument(&give.r9)?;
        let stack = give.stack.iter().map(argument).collect::<Result<Vec<_>>>()?;
        let mut steps = Vec::new();
        if let Some((lookup, prepare)) = prepare {
            for (index, (item, values)) in batch.iter().enumerate() {
                let row = put(&[0; ROW])?;
                let descriptor = table + (FIRST_DESCRIPTOR + index * DESCRIPTOR) as u64;
                steps.push(Step::Call {
                    function: lookup,
                    rcx: row,
                    rdx: u64::from(item.id.cast_unsigned() & 0x0FFF_FFFF),
                });
                steps.push(Step::Call { function: prepare, rcx: row, rdx: descriptor });
                let is_inside = |(at, _): &&(i32, i32)| (0..=DESCRIPTOR as i32 - 4).contains(at);
                let write = |(at, value): &(i32, i32)| Step::Write { address: offset(descriptor, *at), value: *value };
                steps.extend(values.iter().filter(is_inside).map(write));
            }
        }
        let call = GiveCall { function, manager, table, status, r9, stack: &stack, steps: &steps };
        run(game, &buffers, &give_code(&call), words)?;
    }
    Ok(())
}

pub fn give_sp_effect(
    game: &Game,
    offsets: &ReloaderOffsets,
    give: &SpEffectGive,
    id: i32,
    words: &Localization,
) -> Result<()> {
    check_free(game, words)?;
    let version = &offsets.exe_version;
    let finder = Finder { game, version, image: game.image(), words, missing: "PARAM_Tools_SpEffectGib_Unresolved" };
    let function = finder.find(&give.function)?;
    let manager = finder.find(&give.manager)?;
    drop(finder);
    let follow =
        |start: Option<u64>, step: &i32| game.read_pointer(offset(start?, *step)).ok().filter(|pointer| *pointer != 0);
    let player = give.player_path.iter().fold(follow(Some(manager), &0), follow);
    let player = player.ok_or_else(|| AppError::refused(words.get("PARAM_Tools_SpEffectGib_No_Player")))?;
    run(game, &game.buffers(), &sp_effect_code(function, player, id, give.flag, give.xmm2), words)
}
