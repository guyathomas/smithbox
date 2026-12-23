use std::time::Duration;

use sb_contract::Result;

use super::game::Game;
use super::link::{Activity, GameLink, Operation, Waited};
use super::offsets::GameLinkOffsets;
use super::pattern::offset;
use super::request::{describe, Outcome, Request, GAME_ENDED};

const TIMEOUT: Duration = Duration::from_secs(5);
const INTERVAL: Duration = Duration::from_millis(250);

/// Quitting to the title screen (ER). The game's own request (0x1407A4BD0) sets the byte `[[CSMenuManImp]+8]+5D` to 1. Its
/// world step (MoveMapStep) reads it, leaves the world and clears it. Loading back in builds every model anew.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct QuitOut {
    menu_man: u64,
    menu: i32,
    flag: i32,
}

impl QuitOut {
    pub(super) fn find(game: &Game, groups: &[&GameLinkOffsets]) -> Option<Self> {
        groups.iter().filter(|group| !group.quit_out_aob.is_blank()).find_map(|group| {
            let version = group.exe_version.as_str();
            match Self::find_with(game, group) {
                Ok(found) => {
                    let menu_man = found.menu_man;
                    tracing::info!("[Game Link] Quit out ({version} offsets): CSMenuManImp global 0x{menu_man:X}");
                    Some(found)
                }
                Err(problem) => {
                    tracing::info!("[Game Link] Quit out unavailable with the {version} offsets: {problem}.");
                    None
                }
            }
        })
    }

    fn find_with(game: &Game, group: &GameLinkOffsets) -> Result<Self, String> {
        let (Some(pattern), Some(aob_offset), Some(menu_man), Some(menu), Some(flag)) = (
            group.quit_out_aob.pattern(),
            group.quit_out_aob_offset.hex(),
            group.quit_out_menu_man_relative_offset.relative(),
            group.quit_out_menu_offset.hex(),
            group.quit_out_flag_offset.hex(),
        ) else {
            return Err("incomplete offsets".to_owned());
        };
        let tail = game.scan_one(&pattern).map_err(|error| error.message)?;
        let start = offset(tail.address, aob_offset.wrapping_neg());
        if !group.quit_out_prologue.is_blank() {
            let prologue = group.quit_out_prologue.pattern().ok_or("incomplete offsets")?;
            if !game.matches(start, &prologue).map_err(|error| error.message)? {
                return Err("unexpected function start".to_owned());
            }
        }
        let menu_man = game.target(start, menu_man).map_err(|error| error.message)?;
        Ok(Self { menu_man, menu, flag })
    }

    /// Outside the world nothing reads the byte, and one that was left would end the next session as soon as it loads.
    fn run(self, link: &GameLink, game: &Game) -> Result<Outcome> {
        let menu = {
            let _access = link.lock();
            match game.read_pointer(self.menu_man)? {
                0 => 0,
                menu_man => game.read_pointer(offset(menu_man, self.menu))?,
            }
        };
        if menu == 0 {
            return Ok(Err("GAMELINK_QuitOut_Not_In_World"));
        }
        let flag = offset(menu, self.flag);
        let request = Request::send(link, game, flag, &[1], &[0])?;
        tracing::info!("[Game Link] Quit out requested (flag 0x{flag:X}).");
        Ok(match request.wait(TIMEOUT, INTERVAL)? {
            Waited::Met => Ok("GAMELINK_QuitOut_Done"),
            Waited::GameEnded => Err(GAME_ENDED),
            Waited::TimedOut => {
                tracing::info!("[Game Link] Quit out not taken within 5 s; request withdrawn.");
                Err("GAMELINK_QuitOut_Not_Taken")
            }
        })
    }
}

impl Operation {
    /// Asks the game to quit to the title screen, and checks for up to 5 seconds whether it does. The outcome is in the
    /// [`Status`](super::Status), and here.
    pub fn quit_out(&self) -> Result<()> {
        self.show(Activity::QuittingOut, || {
            let link = self.link();
            let ended = quit_out(link);
            let message = ended.clone().unwrap_or_else(|error| error.message);
            link.change(|status| status.last_quit_out = Some(message));
            ended.map(drop)
        })
    }
}

fn quit_out(link: &GameLink) -> Result<String> {
    let (game, quit_out) = link.lock().quit_out()?;
    let outcome = match quit_out {
        Some(quit_out) => quit_out.run(link, &game),
        None => Ok(Err("GAMELINK_QuitOut_Unavailable")),
    };
    describe(link, &game, outcome, "GAMELINK_QuitOut_Failed")
}
