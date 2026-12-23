/// The Havok build inside a game, as far as it decides which files the game takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HkxHavok {
    /// Dark Souls II, the original release: 32-bit files, which Smithbox doesn't write
    V2012,
    /// Dark Souls III and Scholar of the First Sin
    V2014,
    /// Dark Souls Remastered
    V2015,
    /// Sekiro
    V2016,
    /// Elden Ring and Nightreign
    V2018,
    /// Armored Core VI
    V2019,
}
