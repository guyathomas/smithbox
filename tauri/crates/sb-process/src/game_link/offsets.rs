use std::path::Path;

use sb_contract::{AppError, Result};
use sb_settings::settings::json;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};

use super::pattern::{parse_bytes, parse_hex, Pattern, Relative};

/// Where things are in one version of a game's program. The files are in a folder for each game, one for each version.
pub trait OffsetGroup: DeserializeOwned {
    /// Such as `eldenring.exe`.
    fn exe_name(&self) -> &str;

    /// Such as `2.7.2.0`.
    fn exe_version(&self) -> &str;
}

/// All versions that one tool knows of a game.
#[derive(Debug, Clone)]
pub struct OffsetGroups<T>(Vec<T>);

impl<T: OffsetGroup> OffsetGroups<T> {
    /// Reads every `.json` file of a folder. A game that has none isn't supported by the tool. A file that can't be read
    /// is handed to `unreadable` and left out.
    pub fn load(folder: &Path, mut unreadable: impl FnMut(&Path, AppError)) -> Self {
        let mut groups: Vec<T> = Vec::new();
        let Ok(files) = folder.read_dir() else { return Self(groups) };
        let mut files: Vec<_> = files.flatten().map(|file| file.path()).collect();
        files.retain(|file| file.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("json")));
        files.sort();
        for file in files {
            match read::<T>(&file) {
                Ok(Some(group)) if !groups.iter().any(|other| other.exe_version() == group.exe_version()) => {
                    groups.push(group);
                }
                Ok(_) => {}
                Err(error) => unreadable(&file, error),
            }
        }
        Self(groups)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.0.iter()
    }

    /// The program to look for, from the first group that names one. Empty when there is none.
    pub fn exe_name(&self) -> &str {
        self.0.iter().map(T::exe_name).find(|name| !name.trim().is_empty()).unwrap_or_default()
    }

    /// The groups in the order to try them: the one for this version, then the others from the newest on. What is found by
    /// a pattern is usually still there in a later version.
    pub fn for_version(&self, exe_version: &str) -> Vec<&T> {
        let mut groups: Vec<_> = self.0.iter().collect();
        groups.sort_by_cached_key(|group| {
            let version = group.exe_version();
            (version != exe_version, std::cmp::Reverse(version_key(version)))
        });
        groups
    }
}

fn read<T: OffsetGroup>(file: &Path) -> Result<Option<T>> {
    let bytes = std::fs::read(file)?;
    json::from_str(&json::decode(&bytes))
}

/// The parts of `Version.TryParse`. A part that isn't there comes before a 0, and what is no version counts as `0.0`.
fn version_key(version: &str) -> [i32; 4] {
    let mut key = [-1; 4];
    let parts: Vec<_> = version.split('.').collect();
    let is_version = (2..=4).contains(&parts.len())
        && key.iter_mut().zip(&parts).all(|(key, part)| {
            *key = part.trim().parse().unwrap_or(-1);
            *key >= 0
        });
    if is_version {
        key
    } else {
        [0, 0, -1, -1]
    }
}

/// One value of an offset file as it is written there. Blank when the file doesn't have it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Field(String);

impl Field {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_blank(&self) -> bool {
        self.0.trim().is_empty()
    }

    pub fn is(&self, name: &str) -> bool {
        self.0.eq_ignore_ascii_case(name)
    }

    pub fn hex(&self) -> Option<i32> {
        parse_hex(&self.0)
    }

    pub fn relative(&self) -> Option<Relative> {
        Relative::parse(&self.0)
    }

    pub fn pattern(&self) -> Option<Pattern> {
        Pattern::parse(&self.0)
    }

    pub fn bytes(&self) -> Option<Vec<u8>> {
        parse_bytes(&self.0)
    }
}

impl From<&str> for Field {
    fn from(text: &str) -> Self {
        Self(text.to_owned())
    }
}

impl<'de> Deserialize<'de> for Field {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Written as null it is missing, too
        Ok(Self(Option::deserialize(deserializer)?.unwrap_or_default()))
    }
}

/// What the link needs to know about a game: its program, and the actions it offers there. From
/// `Assets/Game Link/<game>/*.json`.
///
/// A name that ends in `aob` is a [`Pattern`], one in `relative_offset` a [`Relative`] from the start of its match. All
/// other numbers are in base 16.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameLinkOffsets {
    pub exe_name: Field,
    pub exe_version: Field,

    /// Quitting to the title screen, if the game has it. The function that asks for it begins `quit_out_aob_offset` bytes
    /// before the match, with `quit_out_prologue`. It sets the byte `[[menu_man] + menu_offset] + flag_offset` to 1.
    pub quit_out_aob: Field,
    pub quit_out_aob_offset: Field,
    pub quit_out_prologue: Field,
    /// Of the global with the menu manager, from the start of the function.
    pub quit_out_menu_man_relative_offset: Field,
    pub quit_out_menu_offset: Field,
    pub quit_out_flag_offset: Field,

    /// How the world is loaded again from the save: `LoadSlot`, or blank where that isn't possible.
    ///
    /// Each field of GameMan is found by the pattern of a function that returns it, such as `mov rax,[GameMan];
    /// mov eax,[rax+LoadSlot]; ret`: where GameMan's global is, and where the offset of the field stands in the match.
    pub world_reload_method: Field,
    pub world_load_slot_aob: Field,
    pub world_load_slot_game_man_relative_offset: Field,
    pub world_load_slot_field_offset: Field,
    /// Blank where the game can't be told to save (AC6). Then its last save is loaded as it is.
    pub world_save_request_aob: Field,
    pub world_save_request_game_man_relative_offset: Field,
    pub world_save_request_field_offset: Field,
    /// Blank where only `world_fixed_slot` can be loaded (AC6).
    pub world_current_slot_aob: Field,
    pub world_current_slot_game_man_relative_offset: Field,
    pub world_current_slot_field_offset: Field,
    pub world_fixed_slot: Field,

    /// How the event flags are stored:
    /// - `VirtualMemory` (ER, NR, AC6): the manager holds a CSFD4VirtualMemoryFlag, which is a buffer of slots and a tree from
    ///   block to entry. With the offsets of the buffer pointer, the slot count, the bytes and the flags for each block, the
    ///   head node of the tree and, if the game has one, the layout mode. When that changes, the tree has to be read again.
    /// - `Sprj` (DS3, SDT, DS1R): the manager holds tables of groups with a record for each world block, and a byte that says
    ///   whether they are ready. The world blocks come from FieldArea and its world info.
    /// - `Hashed` (DS2S): blocks of 10,000 flags in lists, `event_flag_bucket_count` of them.
    pub event_flag_layout: Field,
    /// A load of the global with the flag manager. Several matches are fine if all of them load the same global.
    pub event_flag_man_aob: Field,
    pub event_flag_man_relative_offset: Field,
    /// Offsets to follow from the global to the manager, such as `0x70/0x20`. Blank: there are none.
    pub event_flag_man_path: Field,
    pub event_flag_world_area_stride: Field,
    pub event_flag_buckets_offset: Field,
    pub event_flag_bucket_count: Field,
    pub event_flag_buffer_offset: Field,
    pub event_flag_slot_count_offset: Field,
    pub event_flag_block_bytes_offset: Field,
    pub event_flag_block_flags_offset: Field,
    pub event_flag_tree_offset: Field,
    pub event_flag_layout_mode_offset: Field,
    pub event_flag_groups_offset: Field,
    pub event_flag_ready_offset: Field,
    pub event_flag_field_area_aob: Field,
    pub event_flag_field_area_relative_offset: Field,
    pub event_flag_world_info_offset: Field,
    pub event_flag_world_block_stride: Field,
    /// Flags that are on, or off, whenever a character is loaded.
    pub event_flag_always_on: Field,
    pub event_flag_always_off: Field,
}

impl OffsetGroup for GameLinkOffsets {
    fn exe_name(&self) -> &str {
        self.exe_name.as_str()
    }
    fn exe_version(&self) -> &str {
        self.exe_version.as_str()
    }
}

/// Where the reload of characters is asked for. From `Assets/Character Reloader/<game>/*.json`
/// (`CharacterReloaderOffsets.cs`). horkrux and Meowmaritus found out how it works.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CharacterOffsets {
    pub exe_name: Field,
    pub exe_version: Field,

    /// `Call`: the game's own RequestReloadChr is called. `Queue`: that function isn't in the game any more, so a request is
    /// put into the list that it filled.
    pub method: Field,
    /// Code that loads the global with WorldChrMan.
    pub world_chr_man_aob: Field,
    pub world_chr_man_aob_relative_offset: Field,

    /// For `Call`: code that calls RequestReloadChr. Blank: `world_chr_man_aob` does that too.
    pub request_function_aob: Field,
    pub request_function_aob_relative_offset: Field,
    /// For `Call`, blank where it isn't known: a flag without which the game doesn't reload the player's character (c0000).
    pub player_reload_flag_aob: Field,
    pub player_reload_flag_aob_relative_offset: Field,

    /// For `Queue`: the fields of WorldChrMan.
    pub reload_list_offset: Field,
    pub reload_count_offset: Field,
    pub reload_timer_offset: Field,
    /// For `Queue`: the instruction that has the game free a finished request. It is changed, because the request isn't from
    /// the game's own memory.
    pub crash_patch_aob: Field,
    /// How far before the end of the match that instruction is.
    pub crash_patch_dist_from_end_of_aob: Field,
    pub crash_patch_bytes: Field,
}

impl OffsetGroup for CharacterOffsets {
    fn exe_name(&self) -> &str {
        self.exe_name.as_str()
    }
    fn exe_version(&self) -> &str {
        self.exe_version.as_str()
    }
}

#[cfg(test)]
mod tests {
    use sb_contract::ProjectType;
    use sb_settings::Assets;

    use super::*;
    use crate::game_link::testing::TestFolder;

    fn versions<T: OffsetGroup>(groups: &[&T]) -> Vec<String> {
        groups.iter().map(|group| group.exe_version().to_owned()).collect()
    }

    #[test]
    fn tries_the_running_version_first_and_then_the_newest() {
        let folder = TestFolder::new();
        for version in ["1.2.0.0", "1.10.0.0", "1.2", "any", "1.9.0.0"] {
            folder.put(&format!("{version}.json"), &format!(r#"{{"exeVersion": "{version}", "method": null}}"#));
        }
        let groups = OffsetGroups::<CharacterOffsets>::load(folder.path(), |file, _| panic!("{file:?}"));

        assert_eq!(versions(&groups.for_version("1.2.0.0")), ["1.2.0.0", "1.10.0.0", "1.9.0.0", "1.2", "any"]);
        assert_eq!(versions(&groups.for_version("3.0.0.0")), ["1.10.0.0", "1.9.0.0", "1.2.0.0", "1.2", "any"]);
        assert_eq!(groups.exe_name(), "");
    }

    #[test]
    fn leaves_out_what_it_cannot_read() {
        let folder = TestFolder::new();
        folder.put("a.json", r#"{"exeName": " ", "exeVersion": "1.0"}"#);
        folder.put("b.json", "{");
        folder.put("c.JSON", r#"{"exeName": "game.exe", "exeVersion": "2.0", "somethingNew": [1]}"#);
        folder.put("d.json", r#"{"exeName": "second.exe", "exeVersion": "2.0"}"#);
        folder.put("notes.txt", "not an offset file");
        let mut unreadable = Vec::new();
        let groups = OffsetGroups::<GameLinkOffsets>::load(folder.path(), |file, _| {
            unreadable.push(file.file_name().unwrap().to_owned());
        });

        assert_eq!(groups.iter().map(OffsetGroup::exe_version).collect::<Vec<_>>(), ["1.0", "2.0"]);
        assert_eq!(groups.exe_name(), "game.exe");
        assert_eq!(unreadable, ["b.json"]);
        assert!(OffsetGroups::<GameLinkOffsets>::load(&folder.path().join("none"), |_, _| panic!()).is_empty());
    }

    /// A name that is misspelled here would only show up in a running game.
    #[test]
    fn every_value_of_the_files_is_read() {
        fn check<T: OffsetGroup + std::fmt::Debug>(folder: &str) -> usize {
            let folders = Assets::path(folder).read_dir().unwrap().map(|folder| folder.unwrap().path());
            let files = folders.flat_map(|folder| folder.read_dir().unwrap()).map(|file| file.unwrap().path());
            files
                .map(|file| {
                    let written: serde_json::Map<String, serde_json::Value> =
                        json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
                    let written = written.values().filter(|value| value.as_str() != Some("")).count();
                    let group = format!("{:?}", read::<T>(&file).unwrap().unwrap());
                    let read = group.matches("Field(").count() - group.matches("Field(\"\")").count();
                    assert_eq!(read, written, "{file:?}");
                })
                .count()
        }
        assert!(check::<GameLinkOffsets>("Game Link") >= 8);
        assert!(check::<CharacterOffsets>("Character Reloader") >= 5);
    }

    #[test]
    fn the_files_of_the_program_have_what_their_method_needs() {
        let load = |game: ProjectType| {
            let folder = Assets::path("Game Link").join(game.folder());
            OffsetGroups::<GameLinkOffsets>::load(&folder, |file, error| panic!("{file:?}: {error}"))
        };
        let mut games = Vec::new();
        use ProjectType::{AC6, DS1R, DS2, DS2S, DS3, ER, NR, SDT};
        for game in [AC6, DS1R, DS2, DS2S, DS3, ER, NR, SDT] {
            let link = load(game);
            for group in link.iter() {
                games.push((game, group.world_reload_method.as_str().to_owned(), !group.quit_out_aob.is_blank()));
            }

            let folder = Assets::path("Character Reloader").join(game.folder());
            let characters = OffsetGroups::<CharacterOffsets>::load(&folder, |file, error| panic!("{file:?}: {error}"));
            for group in characters.iter() {
                // One connection serves both
                assert_eq!(group.exe_name.as_str(), link.exe_name(), "{game:?}");
                assert!(group.world_chr_man_aob.pattern().is_some());
                assert!(group.world_chr_man_aob_relative_offset.relative().is_some());
                if group.method.is("Call") {
                    assert!(group.request_function_aob_relative_offset.relative().is_some());
                    let flag = &group.player_reload_flag_aob;
                    let relative = group.player_reload_flag_aob_relative_offset.relative();
                    assert_eq!(flag.pattern().is_some(), relative.is_some());
                    assert!(flag.is_blank() || relative.is_some());
                } else {
                    assert!(group.method.is("Queue"), "{game:?}");
                    assert!(group.reload_list_offset.hex().is_some() && group.reload_count_offset.hex().is_some());
                    assert!(group.reload_timer_offset.hex().is_some() && group.crash_patch_bytes.bytes().is_some());
                    assert!(group.crash_patch_aob.pattern().is_some());
                    assert!(group.crash_patch_dist_from_end_of_aob.hex().is_some());
                }
            }
        }
        for (game, reload, quits) in
            [(ER, "LoadSlot", true), (NR, "LoadSlot", false), (AC6, "LoadSlot", false), (DS3, "", false)]
        {
            assert!(games.contains(&(game, reload.to_owned(), quits)), "{game:?} in {games:?}");
        }
    }
}
