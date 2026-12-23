use std::time::Duration;

use sb_contract::Result;

use super::game::Game;
use super::link::{Activity, GameLink, Operation, Waited};
use super::offsets::{Field, GameLinkOffsets};
use super::pattern::offset;
use super::request::{describe, Outcome, Request, GAME_ENDED};

const METHOD: &str = "LoadSlot";
const TIMEOUT: Duration = Duration::from_secs(10);
const INTERVAL: Duration = Duration::from_millis(100);
/// Where the load slot is when no load is asked for.
const NO_SLOT: i32 = -1;

/// Loading the world again from the save, without the title screen (ER, NR, AC6; `WorldReload.cs`).
///
/// The world step's handler for saves and loads (ER 0x140AFD060, NR 0x140C383C0, AC6 0x141272440) loads the slot in
/// GameMan's LoadSlot when that isn't -1, through RequestLoad (ER 0x14067C500, NR 0x1406B15C0, AC6 0x140B91170) and
/// LoadGame, which starts the world again from that save. The games only ever set the field back, so it looks like a way
/// that is left from development. See `Claude/Documentation/Materials and Textures.md` §5d and §5g.
///
/// In ER and NR a byte of GameMan asks for a save, so that nothing is lost. AC6 saves in another way and has none. Its
/// RequestLoad takes slot 0 only; the others load the slot that LoadGame put into CurrentSlot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct WorldReload {
    game_man: u64,
    load_slot: i32,
    save_request: Option<i32>,
    slot: Slot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    /// In this field of GameMan.
    Current(i32),
    Fixed(i32),
}

impl WorldReload {
    pub(super) fn find(game: &Game, groups: &[&GameLinkOffsets]) -> Option<Self> {
        groups.iter().filter(|group| !group.world_reload_method.is_blank()).find_map(|group| {
            let version = group.exe_version.as_str();
            if !group.world_reload_method.is(METHOD) {
                let method = group.world_reload_method.as_str();
                tracing::info!("[Game Link] Reload world: unknown method {method} in the {version} offsets.");
                return None;
            }
            match Self::find_with(game, group) {
                Ok(found) => {
                    tracing::info!("[World Reload] {version} offsets: {found:X?}");
                    Some(found)
                }
                Err(problem) => {
                    tracing::info!("[Game Link] Reload world unavailable with the {version} offsets: {problem}.");
                    None
                }
            }
        })
    }

    fn find_with(game: &Game, group: &GameLinkOffsets) -> Result<Self, String> {
        let (game_man, load_slot) = field(
            game,
            "load slot",
            &group.world_load_slot_aob,
            &group.world_load_slot_game_man_relative_offset,
            &group.world_load_slot_field_offset,
        )?;
        let same_global = |what: &str, (global, field): (u64, i32)| match global == game_man {
            true => Ok(field),
            false => Err(format!("the {what} reads a different global")),
        };
        let save_request = if group.world_save_request_aob.is_blank() {
            None
        } else {
            let found = field(
                game,
                "save request",
                &group.world_save_request_aob,
                &group.world_save_request_game_man_relative_offset,
                &group.world_save_request_field_offset,
            )?;
            Some(same_global("save request", found)?)
        };
        let slot = if group.world_current_slot_aob.is_blank() {
            Slot::Fixed(group.world_fixed_slot.hex().ok_or("neither a current slot nor a fixed slot")?)
        } else {
            let found = field(
                game,
                "current slot",
                &group.world_current_slot_aob,
                &group.world_current_slot_game_man_relative_offset,
                &group.world_current_slot_field_offset,
            )?;
            Slot::Current(same_global("current slot", found)?)
        };
        Ok(Self { game_man, load_slot, save_request, slot })
    }

    pub(super) fn saves_first(&self) -> bool {
        self.save_request.is_some()
    }

    fn run(self, link: &GameLink, game: &Game) -> Result<Outcome> {
        let (game_man, slot) = {
            let _access = link.lock();
            let game_man = game.read_pointer(self.game_man)?;
            let slot = match self.slot {
                _ if game_man == 0 => NO_SLOT,
                Slot::Current(field) => game.read_i32(offset(game_man, field))?,
                Slot::Fixed(slot) => slot,
            };
            if !(0..=9).contains(&slot) {
                return Ok(Err("GAMELINK_World_No_Save"));
            }
            if game.read_i32(offset(game_man, self.load_slot))? != NO_SLOT {
                return Ok(Err("GAMELINK_World_Busy"));
            }
            (game_man, slot)
        };

        // As quitting does it, so that the world isn't loaded from an older save
        if let Some(save_request) = self.save_request {
            let save_request = offset(game_man, save_request);
            let save = Request::send(link, game, save_request, &[1], &[0])?;
            tracing::info!("[World Reload] Save requested (slot {slot}).");
            match save.wait(TIMEOUT, INTERVAL)? {
                Waited::Met => {}
                Waited::GameEnded => return Ok(Err(GAME_ENDED)),
                Waited::TimedOut => {
                    tracing::info!("[World Reload] Save not taken within 10 s; nothing reloaded.");
                    return Ok(Err("GAMELINK_World_Save_Not_Taken"));
                }
            }
        }

        let load_slot = offset(game_man, self.load_slot);
        let load = Request::send(link, game, load_slot, &slot.to_le_bytes(), &NO_SLOT.to_le_bytes())?;
        tracing::info!("[World Reload] Load of slot {slot} requested.");
        Ok(match load.wait(TIMEOUT, INTERVAL)? {
            Waited::Met if self.saves_first() => Ok("GAMELINK_World_Done"),
            Waited::Met => Ok("GAMELINK_World_Done_No_Save"),
            Waited::GameEnded => Err(GAME_ENDED),
            Waited::TimedOut => {
                tracing::info!("[World Reload] Load not taken within 10 s; request withdrawn.");
                Err("GAMELINK_World_Load_Not_Taken")
            }
        })
    }
}

/// The global with GameMan and the offset of one of its fields, from the function that returns that field.
fn field(game: &Game, what: &str, aob: &Field, global: &Field, field_at: &Field) -> Result<(u64, i32), String> {
    let (Some(pattern), Some(global), Some(field_at)) = (aob.pattern(), global.relative(), field_at.hex()) else {
        return Err(format!("incomplete {what} offsets"));
    };
    let describe = |error: sb_contract::AppError| format!("{what}: {}", error.message);
    let at = game.scan_one(&pattern).map_err(describe)?.address;
    let global = game.target(at, global).map_err(describe)?;
    let field = game.read_i32(offset(at, field_at)).map_err(describe)?;
    Ok((global, field))
}

impl Operation {
    /// Saves where the game can, then has it load the same save again. That takes up to 20 seconds. The outcome is in the
    /// [`Status`](super::Status), and here.
    pub fn reload_world(&self) -> Result<()> {
        self.show(Activity::ReloadingWorld, || {
            let link = self.link();
            let ended = reload_world(link);
            let message = ended.clone().unwrap_or_else(|error| error.message);
            link.change(|status| status.last_world_reload = Some(message));
            ended.map(drop)
        })
    }
}

fn reload_world(link: &GameLink) -> Result<String> {
    let (game, world) = link.lock().world()?;
    let outcome = match world {
        Some(world) => world.run(link, &game),
        None => Ok(Err("GAMELINK_World_Unavailable")),
    };
    describe(link, &game, outcome, "GAMELINK_World_Failed")
}
