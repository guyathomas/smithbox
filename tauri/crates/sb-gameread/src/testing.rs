//! For the comparison with the C# readers.

use sb_containers::Game;

use crate::checker::run_reader;
use crate::reader::READERS;
use crate::{GameReadProfile, GameReadReport, ReadError};

/// Runs one reader, by the name of its C# class, on a file that is saved as it is. `None` when the file isn't for it. Panics
/// when there is no such reader, or no rules for the game.
pub fn read(reader: &str, game: Game, name: &str, data: &[u8]) -> Result<Option<GameReadReport>, ReadError> {
    let reader = READERS.iter().find(|one| one.name() == reader).expect("the reader is in the list");
    run_reader(*reader, GameReadProfile::of(game).expect("the game has rules"), "", name, data)
}

/// The names of all readers.
pub fn readers() -> impl Iterator<Item = &'static str> {
    READERS.iter().map(|reader| reader.name())
}
