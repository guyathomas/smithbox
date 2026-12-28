//! The JSON files, as `JSON/*.cs` has them. A null is an empty text or list.

use indexmap::IndexMap;
use sb_contract::{AppError, Result};
use sb_settings::json;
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
    /// `Param Type Info.json`: the types of params whose files don't say them.
    ParamTypeInfo {
        /// Param to type.
        mapping: IndexMap<String, String>,
        /// Params that take the type from here also when the file has a known one.
        exceptions: Vec<String>,
    }

    /// Names and descriptions of a param and its fields in one language.
    AnnotationFile {
        param: String,
        r#type: String,
        name: String,
        description: String,
        fields: Vec<FieldAnnotation>,
    }
    FieldAnnotation {
        field: String,
        name: String,
        description: String,
    }

    /// `Param Enums/*.json`: names for the values of fields.
    ParamEnum {
        key: String,
        names: Vec<LanguageText>,
        options: Vec<EnumOption>,
    }
    EnumOption {
        /// The value, as text.
        key: String,
        names: Vec<LanguageText>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        descriptions: Vec<LanguageText>,
    }
    LanguageText {
        /// The name of the language, such as `English`.
        language: String,
        text: String,
    }
    LanguageName {
        language: String,
        name: String,
        // Saving one label rewrites DisplayNames as a whole. Keep extensions on every translation.
        #[serde(flatten)]
        extra: IndexMap<String, Value>,
    }

    /// `Param Categories/*.json`: a heading in the list of params.
    ParamCategory {
        key: String,
        /// An empty project entry can mask a shipped category in addition mode.
        #[serde(rename = "SmithboxHidden", skip_serializing_if = "std::ops::Not::not")]
        hidden: bool,
        force_bottom: bool,
        force_top: bool,
        display_names: Vec<LanguageName>,
        params: Vec<String>,
    }

    /// `Param Commutativity Groups/*.json`: params whose rows can be pasted into each other.
    CommutativityGroup {
        name: String,
        params: Vec<String>,
    }

    /// `Field Layouts/*.json`: the fields of a param in groups. [`ParamMeta::field_layout`](super::ParamMeta) names it.
    FieldLayout {
        name: String,
        groups: Vec<LayoutGroup>,
        /// Only for Dark Souls II.
        total_chance_lot: Option<ChanceLot>,
    }
    LayoutGroup {
        key: String,
        names: Vec<LanguageName>,
        fields: Vec<String>,
        chance_lot: Option<ChanceLot>,
    }
    /// Shows `target_field` as a share of the sum of `chance_set`.
    ChanceLot {
        target_field: String,
        chance_set: Vec<String>,
    }

    /// `Field Reference Groups/*.json`: the params a field can refer to in Dark Souls II.
    FieldReferenceGroup {
        name: String,
        instances: Vec<FieldReference>,
    }
    FieldReference {
        param: String,
        display_name: String,
    }

    /// The titles of the axes of a curve.
    GraphAnnotation {
        param: String,
        #[serde(rename = "RowID")]
        row_id: String,
        x: String,
        y: String,
    }
    GraphAnnotationFile { groups: Vec<GraphAnnotation>, }

    /// Which FMGs have the names of a param's rows.
    RowFmgAnnotation {
        param: String,
        #[serde(rename = "FmgName_Base")]
        fmg_base: String,
        #[serde(rename = "FmgName_DLC1")]
        fmg_dlc1: String,
        #[serde(rename = "FmgName_DLC2")]
        fmg_dlc2: String,
    }
    RowFmgAnnotationFile { entries: Vec<RowFmgAnnotation>, }

    /// `Icon Configurations/*.json`: where the icons of a field are.
    IconConfiguration {
        name: String,
        file: String,
        sub_texture_prefix: String,
        internal_files: Vec<String>,
        /// Whether only `internal_files` are searched. Without a value that depends on the game's layouts.
        restrict_to_internal_files: Option<bool>,
    }

    /// `Table Params.json`
    TableParamFile { params: Vec<String>, }

    /// `Param Table Names/<language>/*.json`
    TableNameFile {
        param: String,
        entries: Vec<TableNameEntry>,
    }
    TableNameEntry {
        #[serde(rename = "ID")]
        id: i32,
        name: String,
    }

    /// A language of the annotations or the row names, with the folder its files are in.
    Language {
        key: String,
        /// The settings `ParamEditor_Annotation_Language` and `ParamEditor_Import_Language` have this.
        name: String,
        folder: String,
    }
    AnnotationLanguageFile { languages: Vec<Language>, }
    RowNameLanguageFile { options: Vec<Language>, }

    /// The names of a param's rows: a file of `Param Row Names/<language>` and of the project's `Stripped Row Names`.
    RowNames {
        name: String,
        entries: Vec<RowNameEntry>,
    }
    RowNameEntry {
        #[serde(rename = "ID")]
        id: i32,
        /// The name of the first row with this ID, of the second, and so on.
        entries: Vec<String>,
    }

    /// `Stripped Row Names.json`, from before there was a file for each param.
    OldRowNames { params: Vec<OldRowNameParam>, }
    OldRowNameParam {
        name: String,
        entries: Vec<OldRowNameEntry>,
    }
    OldRowNameEntry {
        #[serde(rename = "ID")]
        id: i32,
        index: i32,
        name: String,
    }
}

/// Empty when there is none in that language.
fn in_language<'a>(mut names: impl Iterator<Item = (&'a String, &'a String)>, language: &str) -> &'a str {
    names.find(|(of, _)| *of == language).map_or("", |(_, text)| text)
}

fn text_in<'a>(texts: &'a [LanguageText], language: &str) -> &'a str {
    in_language(texts.iter().map(|entry| (&entry.language, &entry.text)), language)
}

fn name_in<'a>(names: &'a [LanguageName], language: &str) -> &'a str {
    in_language(names.iter().map(|entry| (&entry.language, &entry.name)), language)
}

impl ParamEnum {
    pub fn name(&self, language: &str) -> &str {
        text_in(&self.names, language)
    }

    /// The first option with this value.
    pub fn option(&self, value: &str) -> Option<&EnumOption> {
        self.options.iter().find(|option| option.key == value)
    }
}

impl EnumOption {
    pub fn name(&self, language: &str) -> &str {
        text_in(&self.names, language)
    }

    pub fn description(&self, language: &str) -> &str {
        text_in(&self.descriptions, language)
    }
}

impl ParamCategory {
    pub fn name(&self, language: &str) -> &str {
        name_in(&self.display_names, language)
    }
}

impl LayoutGroup {
    pub fn name(&self, language: &str) -> &str {
        name_in(&self.names, language)
    }
}

/// `Param Reloader/*.json`: where the params of one version of a game are in memory. All numbers are texts, in
/// hexadecimal or decimal.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReloaderOffsets {
    pub exe_name: String,
    pub exe_version: String,
    pub bases: Vec<ReloaderBase>,
}

macro_rules! offsets {
    ($($(#[$outer:meta])* $name:ident { $($(#[$inner:meta])* $field:ident: $type:ty,)* } texts { $($text:ident)* })*) => {$(
        $(#[$outer])*
        #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase", default)]
        pub struct $name {
            $(pub $text: Option<String>,)*
            $($(#[$inner])* pub $field: $type,)*
        }
    )*};
}

offsets! {
    /// See `GameOffsetBase` in the C# for what each is.
    ReloaderBase {
        map_param_offsets: Vec<String>,
        item_give_prepare: Vec<ItemGivePrepare>,
        sp_effect_give: Option<SpEffectGive>,
        param_offsets: Vec<String>,
        #[serde(rename = "itemIDCategories")]
        item_id_categories: Vec<String>,
    } texts {
        param_base_aob param_base_aob_relative_offset param_base param_inner_path param_outer_path map_id_offset
        param_count_offset param_data_offset row_pointer_offset row_header_size
        item_give_layout item_give_max_entries item_give_source item_give_r9 item_give_stack_args
        item_give_func_aob item_give_func_aob_relative_offset item_give_func_offset
        item_give_manager_aob item_give_manager_aob_relative_offset item_give_manager_offset
    }
    SpEffectGive {} texts {
        param func_aob func_aob_relative_offset func_offset
        chr_manager_aob chr_manager_aob_relative_offset chr_manager_offset player_path flag xmm2
    }
    ItemGivePrepare { slots: Vec<String>, } texts {
        param lookup_func_aob lookup_func_aob_relative_offset lookup_func_offset
        prepare_func_aob prepare_func_aob_relative_offset prepare_func_offset
        slot_pool_param slot_pool_field slot_pool_weight_field slot_value_param
    }
}

/// Reads a file as `System.Text.Json` does: a key may be there twice, and a null is allowed everywhere.
pub fn read<T: DeserializeOwned>(data: &[u8]) -> Result<T> {
    let text = json::decode(data);
    // Serde would take a list for the fields in their order
    if !text.trim_start().starts_with('{') {
        return Err(AppError::invalid("The file doesn't hold a JSON object"));
    }
    json::from_str(&text).or_else(|_| {
        let mut value: Value = json::from_str(&text)?;
        remove_nulls(&mut value);
        Ok(serde_json::from_value(value)?)
    })
}

fn remove_nulls(value: &mut Value) {
    match value {
        Value::Object(members) => {
            members.retain(|_, value| !value.is_null());
            members.values_mut().for_each(remove_nulls);
        }
        Value::Array(items) => {
            // Between texts it counts, as for the names of rows with the same ID
            if items.iter().all(|item| item.is_null() || item.is_string()) {
                items.iter_mut().filter(|item| item.is_null()).for_each(|item| *item = Value::String(String::new()));
            }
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
    fn nulls_and_repeated_keys() {
        let text = r#"{ "Name": "a", "Name": null, "Name": "b", "New": 1, "Entries": [null, { "ID": 1, "Entries": ["x", null, "y"] }] }"#;
        let names: RowNames = read(text.as_bytes()).unwrap();
        assert_eq!(names.name, "b");
        assert_eq!(names.entries, [RowNameEntry { id: 1, entries: vec!["x".into(), String::new(), "y".into()] }]);
        assert_eq!(read::<RowNames>(b"{\"Entries\":null}").unwrap(), RowNames::default());
        for wrong in ["", "null", "[]", "{\"Name\":1}", "{} {}"] {
            assert!(read::<RowNames>(wrong.as_bytes()).is_err(), "{wrong}");
        }
    }
}
