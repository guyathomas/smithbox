use std::collections::BTreeMap;

use indexmap::IndexMap;
use sb_contract::event::SettingsChanged;
use sb_contract::{App, AppError, Event, Registry, Result};
use serde::{Deserialize, Serialize, Serializer};
use ts_rs::{Config, TypeVisitor, TS};

use super::json::{to_node, Object};
use super::keybinds::{binding_text, key_code, Action, Binding, Bindings};
use super::{Category, KeybindId, Keybinds, Localization, MousebindId, Settings, Theme};

pub fn register(r: &mut Registry) {
    r.app_query("settings/get", get);
    r.app_edit("settings/set", set);
    r.app_query("settings/keybinds", keybinds);
    r.app_query("settings/theme", theme);
    r.app_query("settings/localization", localization);
    r.app_task("settings/font", super::fonts::font);
}

/// Some of the settings by their C# names: `Partial<Settings>`.
#[derive(Debug, Clone, Default)]
pub struct SettingValues(Object);

impl Serialize for SettingValues {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(to)
    }
}

impl<'de> Deserialize<'de> for SettingValues {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let values = IndexMap::<String, serde_json::Value>::deserialize(from)?;
        let nodes = values.into_iter().map(|(key, value)| Ok((key, to_node(&value)?)));
        nodes.collect::<Result<_>>().map(Self).map_err(serde::de::Error::custom)
    }
}

impl TS for SettingValues {
    type WithoutGenerics = Self;
    type OptionInnerType = Self;

    fn name(cfg: &Config) -> String {
        format!("Partial<{}>", Settings::name(cfg))
    }

    fn inline(cfg: &Config) -> String {
        Self::name(cfg)
    }

    fn visit_dependencies(visitor: &mut impl TypeVisitor)
    where
        Self: 'static,
    {
        visitor.visit::<Settings>();
    }
}

#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(optional_fields)]
pub struct GetSettings {
    /// All settings without it.
    pub keys: Option<Vec<String>>,
}

#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetSettings {
    pub values: SettingValues,
}

fn get(app: &App, args: GetSettings) -> Result<SettingValues> {
    let mut all = app.shared.get::<Settings>().to_object();
    let Some(keys) = args.keys else { return Ok(SettingValues(all)) };
    let found = keys.into_iter().map(|key| match all.swap_remove(&key) {
        Some(value) => Ok((key, value)),
        None => Err(unknown(app, &key)),
    });
    let keys: Result<Object> = found.collect();
    keys.map(SettingValues)
}

fn unknown(app: &App, key: &str) -> AppError {
    AppError::invalid(app.shared.get::<Localization>().format("SETTINGS_Unknown_Setting", &[&key]))
}

/// All of them or, if one is wrong, none. The files follow with the next `save_changed`.
fn set(app: &mut App, args: SetSettings) -> Result<()> {
    let changed = app.shared.update(|settings: &mut Settings| {
        let mut new = settings.clone();
        for (key, value) in &args.values.0 {
            let setting = new.setting(key).ok_or_else(|| unknown(app, key))?;
            setting.read(value).map_err(|error| {
                let localization = app.shared.get::<Localization>();
                AppError::invalid(localization.format("SETTINGS_Wrong_Value", &[key, &error.message]))
            })?;
        }
        new.correct();
        let changed = new.changed_keys(settings);
        *settings = new;
        Ok::<_, AppError>(changed)
    })?;
    if !changed.is_empty() {
        app.emit(Event::SettingsChanged(SettingsChanged { keys: changed.into_iter().map(str::to_owned).collect() }));
    }
    Ok(())
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct KeybindInfo<A> {
    pub id: A,
    pub category: Category,
    /// The localization key of the category's name.
    pub category_title: &'static str,
    /// The localization key of the name.
    pub title: &'static str,
    /// The localization key of the explanation.
    pub help: &'static str,
    /// Not used any more: leave it out of the menu.
    pub hidden: bool,
    pub bindings: Vec<BindingInfo>,
    pub defaults: Vec<BindingInfo>,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BindingInfo {
    /// The number in the file. For the mouse, up to 4 it is `MouseEvent.button`.
    pub key: i32,
    /// `KeyboardEvent.code`. null for no key, one that browsers don't report, and the mouse.
    pub code: Option<&'static str>,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// For menus and tooltips: `Ctrl+S`.
    pub text: String,
}

/// In the order of the shortcuts menu.
#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct KeybindTable {
    pub keys: Vec<KeybindInfo<KeybindId>>,
    pub mouse: Vec<KeybindInfo<MousebindId>>,
}

fn keybinds(app: &App, (): ()) -> Result<KeybindTable> {
    let keybinds = app.shared.get::<Keybinds>();
    let localization = app.shared.get::<Localization>();
    Ok(KeybindTable {
        keys: infos(&keybinds.keys, &localization, key_code),
        mouse: infos(&keybinds.mouse, &localization, |_| None),
    })
}

fn infos<A: Action>(
    bindings: &Bindings<A>,
    localization: &Localization,
    code: fn(i32) -> Option<&'static str>,
) -> Vec<KeybindInfo<A>> {
    let info = |bindings: &[Binding]| {
        let infos = bindings.iter().map(|binding| {
            let Binding { key, ctrl, shift, alt } = *binding;
            BindingInfo { key, code: code(key), ctrl, shift, alt, text: binding_text::<A>(*binding, localization) }
        });
        infos.collect()
    };
    let actions = A::ALL.iter().map(|action| KeybindInfo {
        id: *action,
        category: action.category(),
        category_title: action.category().title(),
        title: action.title(),
        help: action.help(),
        hidden: action.hidden(),
        bindings: info(bindings.get(*action)),
        defaults: info(action.defaults()),
    });
    actions.collect()
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ThemeInfo {
    /// Empty for the user's own colours.
    pub name: String,
    /// Red, green, blue and opacity from 0 to 1, by the C# name: `ImGui_MainBg`.
    pub colors: IndexMap<&'static str, [f32; 4]>,
}

fn theme(app: &App, (): ()) -> Result<ThemeInfo> {
    let theme = app.shared.get::<Theme>();
    Ok(ThemeInfo { name: theme.name.clone(), colors: theme.colors().collect() })
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LocalizationTable {
    pub language: String,
    /// The text of each key in the user's language or else English. The text of a key that isn't here is the key.
    pub texts: BTreeMap<String, String>,
}

fn localization(app: &App, (): ()) -> Result<LocalizationTable> {
    let localization = app.shared.get::<Localization>();
    Ok(LocalizationTable { language: localization.language.clone(), texts: localization.table() })
}
