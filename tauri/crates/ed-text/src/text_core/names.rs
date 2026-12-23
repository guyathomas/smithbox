//! What the FMGs of a container are called (`FmgIdTables.cs`, `TextUtils.cs`). `tables.rs` has the names, by the ID that an
//! FMG has in its binder.

use sb_contract::ProjectType;
use serde::Serialize;
use ts_rs::TS;

use super::tables::GAMES;

/// The tables of one game. The first whose kind is in the path of a container is for it.
pub(super) struct GameTables {
    /// As the messages about missing IDs call the game.
    pub log_name: &'static str,
    pub tables: &'static [(Kind, &'static Table)],
}

pub(super) struct Table {
    /// Of the C# enum, for the same messages.
    pub name: &'static str,
    /// In the order of the IDs.
    pub names: &'static [Name],
}

/// The names of an FMG.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Name {
    pub id: i32,
    /// `Title_Goods_DLC1`: what [`find_text`](super::find_text) looks for.
    pub internal: &'static str,
    /// `Goods`
    pub display: &'static str,
    /// `Title`
    pub group: &'static str,
    /// Empty for the base game, or `DLC 1`.
    pub dlc: &'static str,
}

/// The kinds of containers that have names for their FMGs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Item,
    Menu,
    Sample,
    NgWord,
    SellRegion,
}

impl Kind {
    fn part(self) -> &'static str {
        match self {
            Self::Item => "item",
            Self::Menu => "menu",
            Self::Sample => "sample",
            Self::NgWord => "ngword",
            Self::SellRegion => "sellregion",
        }
    }
}

/// What is known about the FMG with an ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Naming {
    Named(Kind, &'static Name),
    /// The game has names for this kind of container, but none for the ID. `(game, table)`, for a message.
    NotInTable(Kind, &'static str, &'static str),
    /// Dark Souls II, where each FMG is a file with a name.
    File,
    /// The game has no names for such containers.
    None,
}

impl Naming {
    /// Case counts in the path, as in C#.
    pub fn of(game: ProjectType, path: &str, id: i32) -> Self {
        if matches!(game, ProjectType::DS2 | ProjectType::DS2S) {
            return Self::File;
        }
        let Some((_, game)) = GAMES.iter().find(|(other, _)| *other == game) else { return Self::None };
        let Some((kind, table)) = game.tables.iter().find(|(kind, _)| path.contains(kind.part())) else {
            return Self::None;
        };
        match table.names.binary_search_by_key(&id, |name| name.id) {
            Ok(index) => Self::Named(*kind, &table.names[index]),
            Err(_) => Self::NotInTable(*kind, game.log_name, table.name),
        }
    }

    fn name(self) -> Option<&'static Name> {
        match self {
            Self::Named(_, name) => Some(name),
            _ => None,
        }
    }

    /// `TextUtils.GetFmgDisplayName`. `None` where that gives "Unknown".
    pub fn display(self) -> Option<&'static str> {
        self.name().map(|name| name.display)
    }

    /// `TextUtils.GetFmgInternalName`, empty when there is none. The samples of Demon's Souls have never had one. For a file it
    /// is the name of the file: ask [`FmgDoc::internal_name`](super::FmgDoc::internal_name).
    pub fn internal(self) -> &'static str {
        match self {
            Self::Named(kind, name) if kind != Kind::Sample => name.internal,
            _ => "",
        }
    }

    /// `TextUtils.GetFmgGrouping`
    pub fn group(self) -> FmgGroup {
        match self.name().map(|name| name.group) {
            Some("Common") => FmgGroup::Common,
            Some("Menu") => FmgGroup::Menu,
            Some("Title") => FmgGroup::Title,
            Some("Summary") => FmgGroup::Summary,
            // Two FMGs of Nightreign have it without the last letter in C#, so that its grouped list leaves them out
            Some("Description" | "Descriptio") => FmgGroup::Description,
            Some("Effect") => FmgGroup::Effect,
            _ => FmgGroup::Unknown,
        }
    }

    /// `TextUtils.GetFmgDlcGrouping`
    pub fn part(self) -> GamePart {
        match self.name().map(|name| name.dlc) {
            Some("") => GamePart::Base,
            Some("DLC 1") => GamePart::Dlc1,
            Some("DLC 2") => GamePart::Dlc2,
            _ => GamePart::Unknown,
        }
    }
}

/// What the texts of an FMG are for: the headings of the file list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, TS)]
pub enum FmgGroup {
    Common,
    Menu,
    Title,
    Summary,
    Description,
    Effect,
    /// The game has no names for it.
    Unknown,
}

/// What an FMG came with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, TS)]
pub enum GamePart {
    Base,
    Dlc1,
    Dlc2,
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_sorted_and_every_group_is_known() {
        for (game, tables) in GAMES {
            for (_, table) in tables.tables {
                assert!(table.names.is_sorted_by(|a, b| a.id < b.id), "{}", table.name);
                for name in table.names {
                    let naming = Naming::Named(Kind::Item, name);
                    assert_ne!(naming.group(), FmgGroup::Unknown, "{game:?} {name:?}");
                    assert_ne!(naming.part(), GamePart::Unknown, "{game:?} {name:?}");
                }
            }
        }
    }
}
