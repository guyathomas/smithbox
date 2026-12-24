//! Names, descriptions and types of groups and fields, from `Assets/GPARAM` (`GparamData.cs`, `GparamMetaUtils.cs`).

use std::path::Path;
use std::{fs, io};

use sb_contract::{AppError, InFile, Part, ProjectType, Result};
use sb_settings::json;
use sb_settings::localization::Argument;
use sb_settings::{Assets, Localization};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

macro_rules! json {
    ($($(#[$outer:meta])* $name:ident { $($(#[$inner:meta])* $field:ident: $type:ty,)* })*) => {$(
        $(#[$outer])*
        #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "PascalCase", default)]
        pub struct $name { $($(#[$inner])* pub $field: $type,)* }
    )*};
}

json! {
    GroupAnnotation {
        /// The key of the group, or a part of it.
        #[serde(rename = "ID")]
        id: String,
        name: String,
        description: String,
        /// Not offered for adding.
        is_obsolete: bool,
        fields: Vec<FieldAnnotation>,
    }
    FieldAnnotation {
        /// The key of the field, or a part of it.
        #[serde(rename = "ID")]
        id: String,
        name: String,
        description: String,
        /// The class in C#, see [`ValueType::from_class`](super::ValueType::from_class).
        r#type: String,
        /// The key of a [`GparamEnum`].
        r#enum: String,
        is_boolean: bool,
    }

    /// Names for the values of fields.
    GparamEnum {
        key: String,
        names: Vec<LanguageText>,
        options: Vec<EnumOption>,
    }
    EnumOption {
        /// The value, as text.
        key: String,
        names: Vec<LanguageText>,
    }
    LanguageText {
        /// The name of the language, such as `English`.
        language: String,
        text: String,
    }

    Language {
        /// `GparamEditor_Annotation_Language` has this.
        name: String,
        folder: String,
    }
    LanguageFile { languages: Vec<Language>, }
}

/// Empty when there is none in that language.
fn text_in<'a>(texts: &'a [LanguageText], language: &str) -> &'a str {
    texts.iter().find(|text| text.language == language).map_or("", |text| &text.text)
}

impl GparamEnum {
    pub fn name(&self, language: &str) -> &str {
        text_in(&self.names, language)
    }
}

impl EnumOption {
    pub fn name(&self, language: &str) -> &str {
        text_in(&self.names, language)
    }
}

/// The annotations for the game of a project. A part, there as long as the editor is loaded.
#[derive(Debug, Clone, Default)]
pub struct GparamAnnotations {
    languages: Vec<(Language, Vec<GroupAnnotation>)>,
    enums: Vec<GparamEnum>,
}

impl Part for GparamAnnotations {}

impl GparamAnnotations {
    /// Files that can't be read are left out, with a line in the log.
    pub fn load(game: ProjectType, words: &Localization) -> Self {
        Self::load_from(&Assets::path("GPARAM"), game.folder(), words)
    }

    fn load_from(root: &Path, game: &str, words: &Localization) -> Self {
        let root_of_game = root.join(game);
        let languages = languages(&root.join("Annotation Languages.json"), words).into_iter().map(|language| {
            let mut groups: Vec<GroupAnnotation> = Vec::new();
            // An empty folder stands for all of them, as in C#: then there are no files in it
            let folder = root_of_game.join("Gparam Annotations").join(&language.folder);
            for group in read_all::<GroupAnnotation>(&folder, "GPARAM_Data_Failed_Deserialize_GPARAM_Annotation", words)
            {
                if !groups.iter().any(|other| other.name == group.name) {
                    groups.push(group);
                }
            }
            (language, groups)
        });
        let languages = languages.collect();
        let mut enums: Vec<GparamEnum> = Vec::new();
        let folder = root_of_game.join("Gparam Enums");
        for new in read_all::<GparamEnum>(&folder, "GPARAM_Data_Failed_Deserialize_GPARAM_Enum", words) {
            if !enums.iter().any(|other| other.key == new.key) {
                enums.push(new);
            }
        }
        Self { languages, enums }
    }

    /// The languages to choose from.
    pub fn languages(&self) -> impl ExactSizeIterator<Item = &Language> {
        self.languages.iter().map(|(language, _)| language)
    }

    /// The groups that are known, in the order of their files. None in a language that isn't there.
    pub fn groups(&self, language: &str) -> &[GroupAnnotation] {
        self.languages.iter().find(|(known, _)| known.name == language).map_or(&[], |(_, groups)| groups)
    }

    /// The first group whose ID is in the key of the file's group.
    pub fn group(&self, language: &str, key: &str) -> Option<&GroupAnnotation> {
        self.groups(language).iter().find(|group| key.contains(&group.id))
    }

    /// The first field whose ID is in the key of the file's field. Of several groups that match, all are searched.
    pub fn field(&self, language: &str, group: &str, key: &str) -> Option<&FieldAnnotation> {
        let groups = self.groups(language).iter().filter(|known| group.contains(&known.id));
        groups.flat_map(|known| &known.fields).find(|field| key.contains(&field.id))
    }

    /// The key when there is no name.
    pub fn group_name<'a>(&'a self, language: &str, key: &'a str) -> &'a str {
        self.group(language, key).map_or(key, |group| &group.name)
    }

    /// The key when there is no name.
    pub fn field_name<'a>(&'a self, language: &str, group: &str, key: &'a str) -> &'a str {
        self.field(language, group, key).map_or(key, |field| &field.name)
    }

    pub fn enums(&self) -> &[GparamEnum] {
        &self.enums
    }

    pub fn find_enum(&self, key: &str) -> Option<&GparamEnum> {
        self.enums.iter().find(|known| known.key == key)
    }
}

fn languages(file: &Path, words: &Localization) -> Vec<Language> {
    match fs::read(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            vec![Language { name: "English".to_owned(), folder: "English".to_owned() }]
        }
        data => {
            let read = data.in_file(file).and_then(|data| read::<LanguageFile>(&data));
            read.unwrap_or_else(|error| {
                log(words, "GPARAM_Data_Failed_Deserialize_GPARAM_Annotation_Langs", file, &error);
                LanguageFile::default()
            })
            .languages
        }
    }
}

/// In the order that Windows lists them in.
fn read_all<T: DeserializeOwned>(folder: &Path, failed: &str, words: &Localization) -> Vec<T> {
    let list = || -> io::Result<Vec<_>> {
        let entries = fs::read_dir(folder)?.collect::<io::Result<Vec<_>>>()?;
        Ok(entries.into_iter().map(|entry| entry.path()).filter(|path| path.is_file()).collect())
    };
    let mut files = match list() {
        Ok(files) => files,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            log(words, failed, folder, &error.into());
            return Vec::new();
        }
    };
    files.sort_by_cached_key(|file| -> Vec<u16> {
        let name = file.file_name().unwrap_or_default().to_string_lossy().to_uppercase();
        name.encode_utf16().collect()
    });
    let read = files.iter().filter_map(|file| {
        let read = fs::read(file).in_file(file).and_then(|data| read::<T>(&data));
        read.inspect_err(|error| log(words, failed, file, error)).ok()
    });
    read.collect()
}

fn log(words: &Localization, key: &str, file: &Path, error: &AppError) {
    let file = file.display().to_string();
    let arguments: [&dyn Argument; 1] = [&file];
    tracing::error!("{}: {error}", words.format(key, &arguments));
}

/// Reads a file as `System.Text.Json` does: a key may be there twice, and a null is allowed everywhere.
fn read<T: DeserializeOwned>(data: &[u8]) -> Result<T> {
    let mut value: Value = json::from_str(&json::decode(data))?;
    // Serde would take a list for the fields in their order
    if !value.is_object() {
        return Err(AppError::invalid("The file doesn't hold a JSON object"));
    }
    remove_nulls(&mut value);
    Ok(serde_json::from_value(value)?)
}

fn remove_nulls(value: &mut Value) {
    match value {
        Value::Object(members) => {
            members.retain(|_, value| !value.is_null());
            members.values_mut().for_each(remove_nulls);
        }
        Value::Array(items) => {
            items.retain(|item| !item.is_null());
            items.iter_mut().for_each(remove_nulls);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_that_are_wrong_are_left_out() {
        let root = std::env::temp_dir().join(format!("gparam-annotations-{}", std::process::id()));
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let words = Localization::default();
        assert_eq!(GparamAnnotations::load_from(&root, "ER", &words).languages().len(), 1);

        write("Annotation Languages.json", r#"{ "Languages": [{ "Name": "German", "Folder": "de" }, null] }"#);
        write("ER/Gparam Annotations/de/b.json", r#"{ "ID": "B", "Name": "one", "Fields": null }"#);
        write("ER/Gparam Annotations/de/A.json", "\u{feff}{ \"ID\": \"A\", \"Name\": \"one\", \"Description\": null, \"Fields\": [null, { \"ID\": \"x\" }] }");
        write("ER/Gparam Annotations/de/c.json", "[\"C\", \"two\"]");
        write("ER/Gparam Annotations/de/d.json", "{");
        write(
            "ER/Gparam Annotations/de/e.json",
            r#"{ "ID": "AB", "Name": "two", "Fields": [{ "ID": "y", "Name": "Y" }] }"#,
        );
        write(
            "ER/Gparam Enums/a.json",
            r#"{ "Key": "E", "Options": [{ "Key": "0", "Names": [{ "Language": "German", "Text": "null" }] }] }"#,
        );
        write("ER/Gparam Enums/b.json", r#"{ "Key": "E" }"#);
        let annotations = GparamAnnotations::load_from(&root, "ER", &words);
        fs::remove_dir_all(&root).unwrap();

        assert_eq!(annotations.groups("German").iter().map(|group| &group.id).collect::<Vec<_>>(), ["A", "AB"]);
        assert_eq!(annotations.group_name("German", "xAB"), "one");
        // The first group that matches doesn't have the field
        assert_eq!(annotations.field_name("German", "xAB", "y2"), "Y");
        assert_eq!(annotations.field_name("German", "xA", "y2"), "y2");
        assert_eq!(annotations.enums().len(), 1);
        let known = annotations.find_enum("E").unwrap();
        assert_eq!(
            (known.name("German"), known.options[0].name("German"), known.options[0].name("French")),
            ("", "null", "")
        );
        assert!(annotations.find_enum("F").is_none());
    }
}
