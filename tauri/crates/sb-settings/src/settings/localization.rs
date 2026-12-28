//! The texts of the interface (`LOC`), looked up by key in the user's language, then in English.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sb_contract::Shared;
use serde::Deserialize;

use super::types::or_default;
use super::{files, json, Assets, Startup};

const ENGLISH: &str = "English";
/// Shows the keys instead of texts.
const TEST_LANGUAGE: &str = "Test Language";

#[derive(Debug, Clone, Default)]
pub struct Localization {
    /// The [`Language::name`].
    pub language: String,
    /// Those the user can choose from.
    pub languages: Vec<Language>,
    texts: Arc<HashMap<String, String>>,
}

/// An entry of Languages.json.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Language {
    /// The localization key of what the user sees.
    #[serde(deserialize_with = "or_default")]
    pub key: String,
    #[serde(deserialize_with = "or_default")]
    pub name: String,
    #[serde(deserialize_with = "or_default")]
    pub folder: String,
    /// The language of the system it is taken for.
    #[serde(rename = "UICulture", deserialize_with = "or_default")]
    pub ui_culture: String,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct LanguageFile {
    #[serde(deserialize_with = "or_default")]
    languages: Vec<Option<Language>>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct TextFile {
    #[serde(deserialize_with = "or_default")]
    entries: Vec<Text>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Text {
    #[serde(deserialize_with = "or_default")]
    key: String,
    #[serde(deserialize_with = "or_default")]
    text: String,
}

impl Localization {
    /// The text for a key, or the key when there is none.
    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.find(key).unwrap_or(key)
    }

    /// The text with its arguments put in, as `string.Format` does with `{0}`, `{1:F2}` and the like:
    /// `localization.format("PARAM_Rows_Deleted", &[&count, &name])`.
    pub fn format(&self, key: &str, arguments: &[&dyn Argument]) -> String {
        match self.find(key) {
            Some(template) => format(template, arguments),
            None => key.to_owned(),
        }
    }

    /// For keys made from data, where a missing one is expected.
    pub fn has(&self, key: &str) -> bool {
        self.texts.contains_key(key)
    }

    fn find(&self, key: &str) -> Option<&str> {
        if self.language == TEST_LANGUAGE {
            return None;
        }
        self.texts.get(key).map(String::as_str)
    }

    /// Every text that [`get`](Self::get) finds. Empty for the language that shows the keys.
    pub fn table(&self) -> BTreeMap<String, String> {
        if self.language == TEST_LANGUAGE {
            return BTreeMap::new();
        }
        self.texts.iter().map(|(key, text)| (key.clone(), text.clone())).collect()
    }

    /// Reads the texts for the language in `startup`, which is chosen here on the first start.
    pub(super) fn load(startup: &mut Startup) -> Self {
        let folders = [Assets::path("Tauri/Localization"), Assets::path("Localization")];
        Self::load_from(&folders, startup, ui_culture)
    }

    /// Of the folders the first one wins. A language that isn't there leaves `startup` as it is, where C# puts English: the
    /// choice may be of a newer version, or the assets out of reach for once.
    fn load_from(folders: &[PathBuf], startup: &mut Startup, culture: impl FnOnce() -> String) -> Self {
        let languages = read_languages(folders);
        if !startup.SetProgramLanguage {
            if let Some(language) = first_language(&languages, &culture()) {
                startup.Program_Language = language.name.clone();
            }
            startup.SetProgramLanguage = true;
        }

        let known = |name: &str| languages.iter().find(|l| l.name == name && !l.folder.is_empty());
        let language = known(&startup.Program_Language).or_else(|| known(ENGLISH)).cloned().unwrap_or_else(english);

        // Resolve fallback once per load. In particular the default locale
        // should not read, parse and retain a second copy of every English file.
        let mut texts = read_texts(folders, ENGLISH);
        if language.folder != ENGLISH {
            texts.extend(read_texts(folders, &language.folder));
        }
        Self { texts: Arc::new(texts), language: language.name, languages }
    }
}

/// Changes the language of the program. Reads files, so call it in a task, and send `locale-changed` afterwards.
pub fn select_language(shared: &Shared, name: &str) {
    files::select_language(shared, name);
}

/// For when Languages.json can't be read.
fn english() -> Language {
    Language {
        key: "SYS_Language_English".to_owned(),
        name: ENGLISH.to_owned(),
        folder: ENGLISH.to_owned(),
        ui_culture: "en".to_owned(),
    }
}

fn read_languages(folders: &[PathBuf]) -> Vec<Language> {
    let files = folders.iter().filter_map(|folder| files::read_text(&folder.join("Languages.json")).ok().flatten());
    let read = files.filter_map(|text| json::from_str::<LanguageFile>(&text).ok()).next().unwrap_or_default();
    let mut languages: Vec<Language> = read.languages.into_iter().flatten().collect();
    if !languages.iter().any(|language| language.name == ENGLISH) {
        languages.insert(0, english());
    }
    languages
}

/// The texts of a language. Of a key that is there twice, the first one counts. Files that can't be read are skipped.
fn read_texts(folders: &[PathBuf], language: &str) -> HashMap<String, String> {
    let mut texts = HashMap::new();
    for file in folders.iter().flat_map(|folder| files_in(&folder.join(language))) {
        let read = files::read_text(&file).ok().flatten();
        match read.ok_or(None).and_then(|text| json::from_str::<TextFile>(&text).map_err(Some)) {
            Ok(file) => {
                for Text { key, text } in file.entries {
                    texts.entry(key).or_insert(text);
                }
            }
            Err(error) => {
                let why = error.map(|error| error.message).unwrap_or_default();
                tracing::warn!("The texts in {} couldn't be read. {why}", file.display());
            }
        }
    }
    texts
}

/// By name, which is the order Windows lists them in.
fn files_in(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut files: Vec<_> = entries.map(|entry| entry.path()).filter(|path| path.is_file()).collect();
    files.sort_by_key(|path| path.file_name().map(|name| name.to_string_lossy().to_uppercase()));
    files
}

/// Prefer an exact match on the first start. Windows reports a script as the
/// parent of a Chinese region, while the bundled translation uses just "zh".
fn first_language<'a>(languages: &'a [Language], culture: &str) -> Option<&'a Language> {
    let normalized = culture.to_ascii_lowercase();
    let mut candidate = normalized.as_str();
    while !candidate.is_empty() {
        if let Some(language) = languages.iter().find(|language| {
            !language.folder.is_empty()
                && language.name != TEST_LANGUAGE
                && language.ui_culture.eq_ignore_ascii_case(candidate)
        }) {
            return Some(language);
        }
        candidate = match candidate {
            "zh-cn" | "zh-sg" => "zh-hans",
            "zh-tw" | "zh-hk" | "zh-mo" => "zh-hant",
            _ => candidate.rsplit_once('-').map_or("", |(parent, _)| parent),
        };
    }
    None
}

/// `CultureInfo.CurrentUICulture.Name`
#[cfg(windows)]
fn ui_culture() -> String {
    use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};

    let mut name = [0u16; 85];
    // SAFETY: neither function keeps the buffer
    let length = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage().into(), Some(&mut name), 0) };
    let length = usize::try_from(length).unwrap_or(0).saturating_sub(1);
    String::from_utf16_lossy(&name[..length])
}

#[cfg(not(windows))]
fn ui_culture() -> String {
    let set = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|name| std::env::var(name).ok());
    let locale = set.into_iter().find(|value| !value.is_empty()).unwrap_or_default();
    match locale.split(['.', '@']).next().unwrap_or_default() {
        "C" | "POSIX" => String::new(),
        name => name.replace('_', "-"),
    }
}

/// Something that can stand in a text.
pub trait Argument {
    /// The text .NET gives for it, in the invariant culture. An unknown format is ignored.
    fn text(&self, format: &str) -> String;
}

impl<T: Argument + ?Sized> Argument for &T {
    fn text(&self, format: &str) -> String {
        (**self).text(format)
    }
}

impl Argument for str {
    fn text(&self, _: &str) -> String {
        self.to_owned()
    }
}

impl Argument for String {
    fn text(&self, _: &str) -> String {
        self.clone()
    }
}

impl Argument for bool {
    fn text(&self, _: &str) -> String {
        if *self { "True" } else { "False" }.to_owned()
    }
}

macro_rules! integers {
    ($($type:ident)*) => {
        $(impl Argument for $type {
            fn text(&self, format: &str) -> String {
                let digits = |format: &str| format[1..].parse::<usize>().unwrap_or(0);
                match format.as_bytes().first() {
                    Some(b'D' | b'd') => {
                        let sign = if self.to_string().starts_with('-') { "-" } else { "" };
                        format!("{sign}{:0>1$}", self.to_string().trim_start_matches('-'), digits(format))
                    }
                    Some(b'X') => format!("{:01$X}", self, digits(format)),
                    Some(b'x') => format!("{:01$x}", self, digits(format)),
                    // As the digits it has, not through a double
                    Some(b'0' | b'F' | b'f') => real(&self.to_string(), format).unwrap_or_else(|| self.to_string()),
                    _ => self.to_string(),
                }
            }
        })*
    };
}
integers!(i8 i16 i32 i64 isize u8 u16 u32 u64 usize);

/// .NET rounds a number to this many digits before it applies a format such as `0.00`.
const F32_DIGITS: usize = 7;
const F64_DIGITS: usize = 15;

impl Argument for f32 {
    fn text(&self, format: &str) -> String {
        float(f64::from(*self), format, F32_DIGITS).unwrap_or_else(|| sb_params::format_f32(*self))
    }
}

impl Argument for f64 {
    fn text(&self, format: &str) -> String {
        float(*self, format, F64_DIGITS).unwrap_or_else(|| sb_params::format_f64(*self))
    }
}

fn float(value: f64, format: &str, digits: usize) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    match format.strip_prefix(['F', 'f']) {
        // .NET rounds a tie to the even digit here, as Rust does, but away from zero for `0.00`
        Some(decimals) => Some(format!("{value:.*}", fixed_decimals(decimals)?)),
        // Written out again without the exponent. The digits are few, so none are lost
        None => real(&plain(&format!("{value:.*e}", digits - 1)), format),
    }
}

/// The 2 of `F2`.
fn fixed_decimals(digits: &str) -> Option<usize> {
    if digits.is_empty() {
        Some(2)
    } else {
        digits.parse().ok()
    }
}

/// `-1.25e-3` as `-0.00125`
fn plain(scientific: &str) -> String {
    let (number, exponent) = scientific.split_once('e').unwrap_or((scientific, "0"));
    let (sign, number) = number.strip_prefix('-').map_or(("", number), |number| ("-", number));
    let digits = number.replace('.', "");
    match exponent.parse::<i32>().unwrap_or(0) {
        exponent if exponent < 0 => format!("{sign}0.{}{digits}", "0".repeat(exponent.unsigned_abs() as usize - 1)),
        exponent => {
            let whole = exponent as usize + 1;
            let digits = format!("{digits:0<whole$}");
            format!("{sign}{}.{}", &digits[..whole], &digits[whole..])
        }
    }
}

/// A number in decimal digits as `F2` or `0.0##` shows it. `None` for any other format.
fn real(number: &str, format: &str) -> Option<String> {
    let (min_whole, min, max) = match format.strip_prefix(['F', 'f']) {
        Some(decimals) => {
            let decimals = fixed_decimals(decimals)?;
            (1, decimals, decimals)
        }
        None if format.is_empty() => return None,
        None => {
            let (whole, decimals) = format.split_once('.').unwrap_or((format, ""));
            let zeros = decimals.bytes().take_while(|b| *b == b'0').count();
            if whole.bytes().any(|b| b != b'0') || decimals[zeros..].bytes().any(|b| b != b'#') {
                return None;
            }
            (whole.len(), zeros, decimals.len())
        }
    };

    let (sign, number) = number.strip_prefix('-').map_or(("", number), |number| ("-", number));
    let (whole, decimals) = number.split_once('.').unwrap_or((number, ""));
    let mut digits: Vec<u8> = whole.bytes().chain(decimals.bytes().take(max)).collect();
    digits.resize(whole.len() + max, b'0');
    if decimals.as_bytes().get(max).is_some_and(|next| *next >= b'5') {
        // Away from zero
        let mut carry = true;
        for digit in digits.iter_mut().rev() {
            if *digit != b'9' {
                *digit += 1;
                carry = false;
                break;
            }
            *digit = b'0';
        }
        if carry {
            digits.insert(0, b'1');
        }
    }

    let digits = String::from_utf8(digits).ok()?;
    let (whole, decimals) = digits.split_at(digits.len() - max);
    let whole = whole.trim_start_matches('0');
    let shown = decimals.trim_end_matches('0').len().max(min);
    let point = if shown > 0 { "." } else { "" };
    Some(format!("{sign}{whole:0>min_whole$}{point}{}", &decimals[..shown]))
}

/// `string.Format`. A template it would fail on is shown as it is, and so is one without arguments, as in `LOC.Get`.
fn format(template: &str, arguments: &[&dyn Argument]) -> String {
    if arguments.is_empty() {
        return template.to_owned();
    }
    fill(template, arguments).unwrap_or_else(|| template.to_owned())
}

fn fill(template: &str, arguments: &[&dyn Argument]) -> Option<String> {
    let mut out = String::with_capacity(template.len() + 32);
    let mut rest = template;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let brace = &rest[at..=at];
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix(brace) {
            out.push_str(brace);
            rest = after;
            continue;
        }
        if brace == "}" {
            return None;
        }
        let (item, after) = rest.split_once('}')?;
        rest = after;
        let (item, format) = item.split_once(':').unwrap_or((item, ""));
        let (index, width) = item.split_once(',').unwrap_or((item, "0"));
        let text = arguments.get(index.trim_end().parse::<usize>().ok()?)?.text(format);
        let width: i32 = width.trim().parse().ok()?;
        let padding = " ".repeat((width.unsigned_abs() as usize).saturating_sub(text.encode_utf16().count()));
        if width > 0 {
            out.push_str(&padding);
        }
        out.push_str(&text);
        if width < 0 {
            out.push_str(&padding);
        }
    }
    out.push_str(rest);
    Some(out)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde::Deserialize;

    use super::*;

    const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/settings/localization");

    fn fixture<T: serde::de::DeserializeOwned>(name: &str) -> T {
        json::from_str(&fs::read_to_string(Path::new(FIXTURES).join(name)).unwrap()).unwrap()
    }

    #[test]
    fn numbers_are_formatted_as_dotnet_does() {
        #[derive(Deserialize)]
        struct Case {
            kind: String,
            value: String,
            format: String,
            expected: String,
        }
        let mut wrong = Vec::new();
        for Case { kind, value, format, expected } in fixture::<Vec<Case>>("formats.json") {
            let argument: Box<dyn Argument> = match kind.as_str() {
                "double" => Box::new(value.parse::<f64>().unwrap()),
                "single" => Box::new(value.parse::<f64>().unwrap() as f32),
                _ => Box::new(value.parse::<i32>().unwrap()),
            };
            let found = super::format(&format!("<{{0{format}}}>"), &[&*argument]);
            if found != expected {
                wrong.push(format!("{kind} {value} {format}: {found}, not {expected}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn every_text_of_csharp_is_read() {
        #[derive(Deserialize)]
        struct Expected {
            count: usize,
            conflicts: usize,
            hash: String,
        }
        let own = read_texts(&[Assets::path("Tauri/Localization")], ENGLISH);
        for (language, expected) in fixture::<BTreeMap<String, Expected>>("texts.json") {
            let texts: BTreeMap<_, _> = read_texts(&[Assets::path("Localization")], &language).into_iter().collect();
            // FNV-1a
            let all = texts.iter().flat_map(|(key, text)| [key.as_bytes(), b"\0", text.as_bytes(), b"\0"].concat());
            let hash =
                all.fold(0xCBF2_9CE4_8422_2325_u64, |hash, b| (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
            assert_eq!(
                (texts.len(), format!("{hash:016X}")),
                (expected.count, expected.hash),
                "{language}: if its files changed, run the generator"
            );
            assert_eq!(expected.conflicts, 0, "the order of the files would matter");
            assert!(own.keys().all(|key| !texts.contains_key(key)), "a text of the rewrite hides one of C#");
        }
    }

    impl Argument for Box<dyn Argument> {
        fn text(&self, format: &str) -> String {
            (**self).text(format)
        }
    }

    #[test]
    fn templates_are_filled_as_dotnet_does() {
        #[derive(Deserialize)]
        struct Case {
            template: String,
            expected: String,
        }
        for Case { template, expected } in fixture::<Vec<Case>>("templates.json") {
            assert_eq!(super::format(&template, &[&"a", &5]), expected, "{template}");
        }
        // C# fails on these
        for template in ["{0", "}", "{x}", "{2}", "{0}}", "{}", "{0,x}"] {
            assert_eq!(super::format(template, &[&"a", &5]), template);
        }
        assert_eq!(super::format("{{0}} {0}", &[]), "{{0}} {0}");
    }

    fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("sb-settings-loc-{name}-{}", std::process::id()));
        for (file, text) in files {
            let file = folder.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        folder
    }

    #[test]
    fn first_start_prefers_a_region_then_a_script_then_the_language() {
        let language = |name: &str| Language {
            name: name.to_owned(),
            folder: name.to_owned(),
            ui_culture: name.to_owned(),
            ..Language::default()
        };
        let available = ["zh", "zh-Hans", "zh-Hant", "zh-CN", "de"].map(language);
        let chosen = |culture| first_language(&available, culture).map(|l| l.name.as_str());
        assert_eq!(chosen("zh-cn"), Some("zh-CN"));
        assert_eq!(chosen("zh-SG"), Some("zh-Hans"));
        assert_eq!(chosen("zh-HK"), Some("zh-Hant"));
        assert_eq!(chosen("zh-Hant-TW"), Some("zh-Hant"));
        assert_eq!(chosen("de-CH"), Some("de"));
        assert_eq!(chosen(""), None);
    }

    #[test]
    fn a_text_comes_from_the_language_then_english_then_is_the_key() {
        let languages = r#"{ "Languages": [null, { "Name": "Chinese", "Folder": "Chinese", "UICulture": "zh" },
            { "Name": "Deutsch", "Folder": "German", "UICulture": "de" }, { "Name": "Test Language", "Folder": "Empty" }] }"#;
        let base = folder(
            "base",
            &[
                ("Languages.json", languages),
                ("English/A.json", r#"{ "Entries": [{ "Key": "one", "Text": "1" }, { "Key": "two", "Text": "2" }] }"#),
                (
                    "English/b.json",
                    r#"{ "Entries": [{ "Key": "one", "Text": "later" }, { "Key": "three", "Text": "{0}" }] }"#,
                ),
                ("English/broken.json", "{"),
                ("German/a.json", "\u{feff}{ \"Entries\": [{ \"Key\": \"one\", \"Text\": \"eins\" }] }"),
            ],
        );
        let own = folder("own", &[("English/x.json", r#"{ "Entries": [{ "Key": "two", "Text": "own" }] }"#)]);
        let folders = [own.clone(), base.clone()];
        let load =
            |startup: &mut Startup, culture: &str| Localization::load_from(&folders, startup, || culture.to_owned());

        let mut startup = Startup::default();
        let german = load(&mut startup, "de-AT");
        assert_eq!((startup.Program_Language.as_str(), startup.SetProgramLanguage), ("Deutsch", true));
        assert_eq!([german.get("one"), german.get("two"), german.get("four")], ["eins", "own", "four"]);
        assert_eq!(german.format("three", &[&7]), "7");
        assert_eq!(german.format("four", &[&7]), "four");
        assert!(german.has("three") && !german.has("four"));
        assert_eq!(german.table().into_values().collect::<Vec<_>>(), ["eins", "{0}", "own"]);
        assert_eq!(german.languages[0].name, "English", "English is always there");

        // Only the first start looks at the system
        startup.Program_Language = "Klingon".to_owned();
        assert_eq!(load(&mut startup, "de-AT").get("one"), "1");
        assert_eq!(startup.Program_Language, "Klingon");

        let mut startup = Startup::default();
        assert_eq!(load(&mut startup, "zh-CN").language, "Chinese");
        assert_eq!(load(&mut startup, "de-DE").language, "Chinese");
        assert_eq!(load(&mut Startup::default(), "zh-Hans-CN").language, "Chinese");
        assert_eq!(load(&mut Startup::default(), "de").language, "Deutsch");
        assert_eq!(load(&mut Startup::default(), "ko-KR").language, "English");

        startup.Program_Language = TEST_LANGUAGE.to_owned();
        let keys = load(&mut startup, "");
        assert_eq!((keys.get("one"), keys.format("three", &[&1]).as_str(), keys.table().len()), ("one", "three", 0));
        assert!(keys.has("one"));
        // Switching language rereads the files, while commands that hold
        // an earlier snapshot still see their original translations.
        fs::write(own.join("English/x.json"), r#"{ "Entries": [{ "Key": "two", "Text": "updated" }] }"#).unwrap();
        startup.Program_Language = ENGLISH.to_owned();
        let updated = load(&mut startup, "");
        assert_eq!(updated.table()["two"], "updated");
        assert_eq!(german.get("two"), "own");
        for folder in folders {
            fs::remove_dir_all(folder).unwrap();
        }
    }
}
