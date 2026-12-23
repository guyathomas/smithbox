//! `tests/fixtures/param_fields` is made by `parity-app/Generators/ParamFields.cs`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use sb_contract::{ColumnKind, ProjectType, Shared, Widget};
use sb_params::{Param, Value};
use sb_project::vfs::english;
use sb_settings::{
    Assets, FieldLayoutMode, FieldLayoutUnsortedPlacement, Localization, ParamEditorSettings, ParamFieldNameMode,
};
use serde::Deserialize;

use super::fields::{Fields, Item};
use super::rows::{Rows, Values};
use crate::assets::ParamAssets;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    game: String,
    param_type: String,
    version: u64,
    settings: BTreeMap<String, serde_json::Value>,
    data: String,
    shown: Vec<String>,
}

fn settings_of(changed: BTreeMap<String, serde_json::Value>) -> ParamEditorSettings {
    let mut settings =
        ParamEditorSettings { ParamEditor_Field_List_Display_Offsets: true, ..ParamEditorSettings::default() };
    for (name, value) in changed {
        let is_on = value.as_bool().unwrap_or_default();
        let number = value.as_i64().unwrap_or_default() as i32;
        match name.as_str() {
            "ParamEditor_FieldNameMode" => settings.ParamEditor_FieldNameMode = ParamFieldNameMode(number),
            "ParamEditor_Field_List_Allow_Rearrangement" => {
                settings.ParamEditor_Field_List_Allow_Rearrangement = is_on;
            }
            "ParamEditor_Field_List_Display_Padding" => settings.ParamEditor_Field_List_Display_Padding = is_on,
            "ParamEditor_Field_List_Enable_Field_Layouts" => {
                settings.ParamEditor_Field_List_Enable_Field_Layouts = is_on;
            }
            "ParamEditor_Field_List_Field_Layout_Display_Type" => {
                settings.ParamEditor_Field_List_Field_Layout_Display_Type = FieldLayoutMode(number);
            }
            "ParamEditor_Field_List_Unsorted_Field_Placement" => {
                settings.ParamEditor_Field_List_Unsorted_Field_Placement = FieldLayoutUnsortedPlacement(number);
            }
            _ => panic!("{name}"),
        }
    }
    settings
}

fn words() -> std::sync::Arc<Localization> {
    let shared = Shared::default();
    let folder = std::env::temp_dir().join(format!("param-ui-fields-{}", std::process::id()));
    sb_settings::load_from(&shared, &folder);
    let _ = fs::remove_dir_all(folder);
    shared.get::<Localization>()
}

/// What C# shows for a row, but for the lines, which it draws where nothing is between them too.
#[test]
fn every_game_shows_what_csharp_shows() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/param_fields");
    let mut count = 0;
    for file in fs::read_dir(folder).unwrap() {
        let path = file.unwrap().path();
        let case: Case = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let game = (0..100).filter_map(ProjectType::from_number).find(|game| game.folder() == case.game).unwrap();
        let settings = settings_of(case.settings);
        let (assets, _) = ParamAssets::load_from(game, &Assets::path("PARAM"), None, &settings, &english());
        let def = assets.defs[&case.param_type].clone();
        let mut param = Param::from_paramdef(def.clone(), false, case.version).unwrap();
        param.add_row(param.new_row(1, None)).unwrap();
        let data: Vec<_> =
            (0..case.data.len()).step_by(2).map(|at| u8::from_str_radix(&case.data[at..at + 2], 16).unwrap()).collect();
        param.set_row_data(0, &data).unwrap();

        let words = words();
        let fields = Fields::new(&assets, &settings, &words, &def, param.columns());
        let shown: Vec<_> = (0..param.columns().len()).map(|column| !fields.is_hidden(column)).collect();
        let value = |column: usize| param.value(0, &param.columns()[column]).unwrap();
        let items = fields.arrange(game, &shown, &[], &|column| value(column).to_string());
        let values = |column: usize| Values {
            edited: vec![Some(value(column))],
            vanilla: Some(value(column)),
            columns: vec![(ColumnKind::Vanilla, Some(value(column)))],
        };
        let rows = Rows { fields: &fields, offsets: true, shown: &[true], values: &values };
        let mut lines = Vec::new();
        for (item, row) in items.iter().zip(rows.arranged(items.clone())) {
            match item {
                Item::Line => assert!(row.label.is_empty()),
                Item::Heading { label, chance, .. } => {
                    let is_chance = label.starts_with("This lot");
                    match is_chance {
                        true => lines.push(format!("= {label}")),
                        false => lines.push(format!("# {label}")),
                    }
                    if !chance.is_empty() {
                        lines.push(format!("= {chance}"));
                    }
                }
                Item::Field { column, .. } => {
                    let meta = fields.meta(*column).unwrap();
                    let text = &row.cells[0].text[0];
                    assert!(!row.cells[0].differs && row.cells.len() == 2);
                    let marks = if meta.is_bool {
                        " [bool]".to_owned()
                    } else if let Some(options) = fields.options(*column) {
                        assert!(matches!(row.widget, Widget::Enum { .. }), "{}", row.path);
                        let name = options.option(text).map(|option| option.name("English"));
                        format!(" [{}: {}]", options.key, name.unwrap_or_default())
                    } else {
                        String::new()
                    };
                    let text = match (&row.widget, text.as_str()) {
                        (Widget::Bool, "True") => "1",
                        (Widget::Bool, "False") => "0",
                        (_, text) => text,
                    };
                    lines.push(format!("{}: {text}{marks}", row.label));
                }
            }
        }
        for (at, (own, csharp)) in lines.iter().zip(&case.shown).enumerate() {
            assert_eq!(own, csharp, "{} {at}", path.display());
        }
        assert_eq!(lines.len(), case.shown.len(), "{}", path.display());
        count += 1;
    }
    assert_eq!(count, 16);
}

/// A rate that lowers damage, which the game shows as a resistance.
#[test]
fn percentages_as_the_game_shows_them() {
    let mut settings = ParamEditorSettings::default();
    let (assets, _) = ParamAssets::load_from(ProjectType::DS3, &Assets::path("PARAM"), None, &settings, &english());
    let def = assets.defs["EQUIP_PARAM_PROTECTOR_ST"].clone();
    let param = Param::from_paramdef(def.clone(), false, 0).unwrap();
    let words = words();
    for (is_on, expected) in [(false, ["0.25", "1"]), (true, ["75", "0"])] {
        settings.ParamEditor_Field_Input_Display_Traditional_Percentage = is_on;
        let fields = Fields::new(&assets, &settings, &words, &def, param.columns());
        let is_rate = |column: &usize| fields.meta(*column).is_some_and(|meta| meta.is_inverted_percentage);
        let column = (0..param.columns().len()).find(is_rate).unwrap();
        let values = |_: usize| Values {
            edited: vec![Some(Value::F32(0.25))],
            vanilla: Some(Value::F32(1.0)),
            columns: vec![(ColumnKind::Vanilla, Some(Value::F32(1.0)))],
        };
        let row = Rows { fields: &fields, offsets: false, shown: &[true], values: &values }.field(column);
        assert_eq!(row.cells.iter().map(|cell| cell.text[0].as_str()).collect::<Vec<_>>(), expected);
        assert!(row.cells[0].differs);
    }
}
