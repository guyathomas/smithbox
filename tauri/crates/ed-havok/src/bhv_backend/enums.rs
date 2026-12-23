//! The names of the values of enum fields, from `Assets/PARAM/AC6/Tdfs` (`BhvEnums.cs`).

use std::fs;
use std::path::Path;

use indexmap::IndexMap;
use sb_contract::Result;
use sb_io::encoding::decode_shift_jis;
use sb_params::parse_integer;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Which of the enums a field has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum BhvEnum {
    ActionType,
    ActionAiType,
    ActionSoundType,
    AtkActionType,
    LocalActionType,
}

impl BhvEnum {
    pub const ALL: [Self; 5] =
        [Self::ActionType, Self::ActionAiType, Self::ActionSoundType, Self::AtkActionType, Self::LocalActionType];
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BhvEnums([Option<IndexMap<i32, String>>; BhvEnum::ALL.len()]);

impl BhvEnums {
    /// The values and their names in the order of the file. `None` when the file isn't there or couldn't be read.
    pub fn values(&self, of: BhvEnum) -> Option<&IndexMap<i32, String>> {
        self.0[of as usize].as_ref()
    }

    pub fn name(&self, of: BhvEnum, value: i32) -> Option<&str> {
        self.values(of)?.get(&value).map(String::as_str)
    }

    /// Reads what is in the folder. `failed` gets the files that couldn't be read; one that is missing is left out.
    pub(super) fn load(folder: &Path, mut failed: impl FnMut(&Path, std::io::Error)) -> Self {
        let mut enums = Self::default();
        for of in BhvEnum::ALL {
            let path = folder.join(format!("{of:?}Enum.tdf"));
            match fs::read(&path) {
                Ok(data) => enums.0[of as usize] = Some(parse(&decode_shift_jis(&data))),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => failed(&path, error),
            }
        }
        enums
    }
}

/// `"ENUM_NAME"`, `"u8"`, then `"name","value"` in each line. Of a value that is there twice it is the first name.
fn parse(text: &str) -> IndexMap<i32, String> {
    let mut values = IndexMap::new();
    for line in text.lines().skip(2) {
        let Some((name, value)) = line.rsplit_once("\",\"") else { continue };
        let value: Result<i32, _> = parse_integer(value.trim_end_matches('"'));
        if let (Some(name), Ok(value)) = (name.strip_prefix(|_| true), value) {
            values.entry(value).or_insert_with(|| name.to_owned());
        }
    }
    values
}

#[cfg(test)]
mod tests {
    #[test]
    fn lines_that_are_not_a_value_are_left_out() {
        let text = "\"X\"\n\"u8\"\n\"a \",\" b\",\"1\"\r\n\"c\",\"x\"\n\"\",\" 2 \"\nd\n\",\"3\"\n\"e\",\"1\"\n";
        let values: Vec<_> = super::parse(text).into_iter().collect();
        assert_eq!(values, [(1, "a \",\" b".to_owned()), (2, String::new())]);
    }
}
