use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::sync::OnceLock;

use fancy_regex::Regex;
use parking_lot::Mutex;
use sb_contract::ProjectType;
use sb_fields::Value;
use sb_settings::settings::json;
use sb_settings::Assets;
use serde::Deserialize;

/// `Convert.ToInt64(value)`, by which effects, sounds and scripts are found: also a float or a text can hold an id.
pub fn convert_to_i64(value: &Value) -> Option<i64> {
    match value {
        Value::Bool(value) => Some((*value).into()),
        Value::F32(value) => round(f64::from(*value)),
        Value::F64(value) => round(*value),
        Value::String(text) => parse(text),
        value => i64::try_from(value.as_integer()?).ok(),
    }
}

fn round(value: f64) -> Option<i64> {
    let rounded = value.round_ties_even();
    // The greatest i64 isn't an f64; the next one up is
    (rounded >= i64::MIN as f64 && rounded < i64::MAX as f64).then_some(rounded as i64)
}

/// `int.TryParse($"{value}")`, by which param rows are found: only what is written as a whole number is one.
pub fn parse_i32(value: &Value) -> Option<i32> {
    match value {
        // From here on it is written with an exponent
        Value::F32(number) if number.abs() >= 1e9 => None,
        Value::F32(_) | Value::F64(_) => parse(&value.to_string()),
        Value::String(text) => parse(text),
        Value::Enum(value) if value.name().is_some() => None,
        value => i32::try_from(value.as_integer()?).ok(),
    }
}

/// `int.Parse` with the culture that Smithbox has: spaces around it and a sign.
fn parse<T: std::str::FromStr>(text: &str) -> Option<T> {
    text.trim_matches(|c| matches!(c, '\t'..='\r' | ' ')).parse().ok()
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct EnumFile {
    options: Vec<EnumOption>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct EnumOption {
    key: String,
    names: Vec<EnumName>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct EnumName {
    language: String,
    text: String,
}

/// The letter that the names of sounds of a type begin with. Time acts (`SoundType`) and cutscenes (`seType`) number the types
/// alike, and the enum of the time acts has the letters: `4: (p) Cutscene SE`.
pub fn sound_letter(game: ProjectType, sound_type: i32) -> Option<char> {
    static LETTERS: OnceLock<Mutex<HashMap<ProjectType, HashMap<i32, char>>>> = OnceLock::new();
    let game = match game {
        ProjectType::DS1R => ProjectType::DS1,
        ProjectType::DB_NT => ProjectType::DB,
        game => game,
    };
    let mut games = LETTERS.get_or_init(Mutex::default).lock();
    games.entry(game).or_insert_with(|| read_letters(game)).get(&sound_type).copied()
}

fn read_letters(game: ProjectType) -> HashMap<i32, char> {
    let path = Assets::path(&format!("TAE/{}/Enums/SoundType.json", game.folder()));
    let file: Option<EnumFile> = match fs::read(&path) {
        Ok(data) => match json::from_str(&json::decode(&data)) {
            Ok(file) => file,
            Err(error) => {
                tracing::error!("Couldn't read {}, so sounds aren't found by their type: {error}", path.display());
                None
            }
        },
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => {
            tracing::error!("Couldn't read {}, so sounds aren't found by their type: {error}", path.display());
            None
        }
    };
    let pattern = Regex::new(r"\(([a-z])\)").expect("a valid pattern");
    let letter = |option: &EnumOption| {
        let english = option.names.iter().find(|name| name.language == "English")?;
        let letter = pattern.captures(&english.text).ok()??.get(1)?.as_str().chars().next()?;
        Some((parse(&option.key)?, letter))
    };
    file.unwrap_or_default().options.iter().filter_map(letter).collect()
}
