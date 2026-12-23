use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use sb_contract::{AppError, ErrorCode, Result};

use super::game::Game;
use super::link::{GameLink, Waited};

/// A value in the game's memory that asks it for something. The game sets it back when it takes the request. One that it
/// hasn't taken is withdrawn when this is dropped, whatever the reason: it would be carried out at some later time.
///
/// It keeps the process open by itself, so it also works when another tool closes the link meanwhile. The link must not
/// be locked while one is made or dropped.
pub(super) struct Request<'a> {
    link: &'a GameLink,
    sent: Arc<Sent>,
    is_taken: bool,
}

struct Sent {
    game: Game,
    address: u64,
    /// What stands there when nothing is asked for.
    none: Vec<u8>,
}

/// The requests of a link that are in the game right now. The project's end withdraws them, also when the program ends and
/// waits for no task. So this has a lock of its own: a search or a thread in the game holds that of the link for up to 30
/// seconds.
#[derive(Default)]
pub(super) struct Requests(Mutex<Open>);

#[derive(Default)]
struct Open {
    sent: Vec<Arc<Sent>>,
    has_ended: bool,
}

impl Requests {
    /// Withdraws all, and no other can be sent from now on.
    pub(super) fn end(&self) {
        let mut open = self.0.lock();
        open.has_ended = true;
        open.sent.drain(..).for_each(|sent| sent.withdraw());
    }

    /// `Cancelled` when the project is closed.
    pub(super) fn check(&self) -> Result<()> {
        match self.0.lock().has_ended {
            true => Err(AppError::cancelled()),
            false => Ok(()),
        }
    }
}

impl Sent {
    fn withdraw(&self) {
        if self.game.process().has_ended() {
            return;
        }
        if let Err(error) = self.game.write(self.address, &self.none) {
            tracing::warn!("[Game Link] A request that the game didn't take couldn't be withdrawn: {error}");
        }
    }
}

impl<'a> Request<'a> {
    pub(super) fn send(link: &'a GameLink, game: &Game, address: u64, value: &[u8], none: &[u8]) -> Result<Self> {
        let sent = Arc::new(Sent { game: game.again(), address, none: none.to_vec() });
        // Before writing, so that it is withdrawn if that comes to a bad end
        let request = Self { link, sent: sent.clone(), is_taken: false };
        {
            let _access = link.lock();
            let mut open = link.requests().0.lock();
            if open.has_ended {
                return Err(AppError::cancelled());
            }
            open.sent.push(sent);
            game.write(address, value)?;
        }
        Ok(request)
    }

    pub(super) fn wait(mut self, timeout: Duration, interval: Duration) -> Result<Waited> {
        let Sent { game, address, none } = &*self.sent;
        let is_set_back = || Ok(game.read(*address, none.len())? == *none);
        let waited = self.link.poll(timeout, interval, |_| {
            let answer = is_set_back();
            // Asked afterwards: reading may have failed because it ended just now
            (!game.process().has_ended()).then_some(answer)
        })?;
        // It may have been set back by the project's end
        self.link.requests().check()?;
        self.is_taken = waited == Waited::Met;
        Ok(waited)
    }
}

impl Drop for Request<'_> {
    fn drop(&mut self) {
        let _access = self.link.lock();
        let mut open = self.link.requests().0.lock();
        let Some(at) = open.sent.iter().position(|sent| Arc::ptr_eq(sent, &self.sent)) else { return };
        let sent = open.sent.swap_remove(at);
        if !self.is_taken {
            sent.withdraw();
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
        Err(error) if error.code == ErrorCode::Cancelled => Err(error),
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
