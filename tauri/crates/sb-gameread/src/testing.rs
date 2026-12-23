//! For the comparison with the C# readers.

use sb_containers::Game;

use crate::checker::run_reader;
use crate::reader::{GameFileReader, READERS};
use crate::work::Work;
use crate::{GameFile, GameReadProfile, GameReadReport, ReadError};

/// Runs one reader, by the name of its C# class, on a file that is saved as it is. `None` when the file isn't for it. Panics
/// when there is no such reader, or no rules for the game.
pub fn read(reader: &str, game: Game, name: &str, data: &[u8]) -> Result<Option<GameReadReport>, ReadError> {
    run_reader(find(reader), GameReadProfile::of(game).expect("the game has rules"), "", name, data)
}

fn find(reader: &str) -> &'static dyn GameFileReader {
    *READERS.iter().find(|one| one.name() == reader).expect("the reader is in the list")
}

/// Whether one reader stops before the end of a file because there is too much to read. Its report is only kept when something
/// fatal was found until then.
pub fn gives_up(reader: &str, game: Game, name: &str, data: &[u8]) -> bool {
    let work = Work::new(data.len());
    let mut report = GameReadReport::new(name, GameReadProfile::of(game).expect("the game has rules"), "");
    let result = find(reader).check(name, GameFile::new(data, &work), &mut report);
    result.is_err() && work.check().is_err()
}

/// The names of all readers.
pub fn readers() -> impl Iterator<Item = &'static str> {
    READERS.iter().map(|reader| reader.name())
}
