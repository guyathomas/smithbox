use std::time::Duration;

use sb_contract::{AppError, Result};

use super::game::Game;
use super::link::{GameLink, Waited};

/// A value in the game's memory that asks it for something. The game sets it back when it takes the request. One that it
/// hasn't taken is withdrawn when this is dropped, whatever the reason: it would be carried out at some later time.
///
/// It keeps the process open by itself, so it also works when another tool closes the link meanwhile. The link must not
/// be locked while one is made or dropped.
pub(super) struct Request<'a> {
    link: &'a GameLink,
    game: &'a Game,
    address: u64,
    /// What stands there when nothing is asked for.
    none: Vec<u8>,
    is_taken: bool,
}

impl<'a> Request<'a> {
    pub(super) fn send(link: &'a GameLink, game: &'a Game, address: u64, value: &[u8], none: &[u8]) -> Result<Self> {
        // Before writing, so that it is withdrawn if that comes to a bad end
        let request = Self { link, game, address, none: none.to_vec(), is_taken: false };
        {
            let _access = link.lock();
            game.write(address, value)?;
        }
        Ok(request)
    }

    pub(super) fn wait(mut self, timeout: Duration, interval: Duration) -> Result<Waited> {
        let is_set_back = || Ok(self.game.read(self.address, self.none.len())? == self.none);
        let waited = self.link.poll(timeout, interval, |_| {
            let answer = is_set_back();
            // Asked afterwards: reading may have failed because it ended just now
            (!self.game.process().has_ended()).then_some(answer)
        })?;
        self.is_taken = waited == Waited::Met;
        Ok(waited)
    }
}

impl Drop for Request<'_> {
    fn drop(&mut self) {
        if self.is_taken || self.game.process().has_ended() {
            return;
        }
        let _access = self.link.lock();
        if let Err(error) = self.game.write(self.address, &self.none) {
            tracing::warn!("[Game Link] A request that the game didn't take couldn't be withdrawn: {error}");
        }
    }
}

/// How an action on the game ended: the key of a text either way.
pub(super) type Outcome = Result<&'static str, &'static str>;

/// What it says when the game ended in the middle of it.
pub(super) const GAME_ENDED: &str = "GAMELINK_State_Not_Running";

/// The text for the user, as an error unless it is done. `failed` is for an error that came up in between.
pub(super) fn describe(link: &GameLink, game: &Game, outcome: Result<Outcome>, failed: &str) -> Result<String> {
    let refused = |why| Err(AppError::refused(link.text(why, &[link.offsets().exe_name()])));
    match outcome {
        Ok(Ok(done)) => Ok(link.text(done, &[&time()])),
        Ok(Err(why)) => refused(why),
        Err(_) if game.process().has_ended() => refused(GAME_ENDED),
        Err(error) => {
            let message = link.text(failed, &[&error.message]);
            tracing::error!("[Game Link] {message}");
            Err(AppError { message, ..error })
        }
    }
}

fn time() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}
