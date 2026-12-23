//! What reaches into the running game: the link to its process, and the tools that no single editor owns.

pub mod game_link;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("sb-process/game_link", game_link::register);
}
