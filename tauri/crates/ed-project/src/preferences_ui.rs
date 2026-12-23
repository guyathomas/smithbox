//! What the settings and shortcut pages change beside the values themselves, for which `sb-settings` has commands: bindings,
//! the theme, the language, and what a setting can be chosen from. Package `core-preferences-ui`.

use std::fs;

use ed_param::assets::ParamAssets;
use parking_lot::Mutex;
use sb_contract::event::SettingsChanged;
use sb_contract::{App, AppError, Event, InFile, Project, Registry, Result, TaskContext};
use sb_core::app_host::{log_warning, text};
use sb_project::project_model::ProjectModel;
use sb_settings::keybinds::key_from_code;
use sb_settings::{
    export_theme, json, save_changed, select_language, select_theme, Action, Assets, Binding, Bindings, KeybindId,
    Keybinds, Localization, MousebindId, Settings, Theme,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    r.app_task("settings/save", |cx, what: Saved| {
        save_changed(cx.shared())?;
        let key = match what {
            Saved::Preferences => "PREF_Preferences_Saved",
            Saved::Shortcuts => "INPUT_Saved_Keybinds",
        };
        tracing::info!("{}", cx.shared().get::<Localization>().get(key));
        Ok(())
    });
    r.app_task("settings/reset", |cx, (): ()| {
        cx.shared().update(|settings: &mut Settings| *settings = Settings::default());
        // A theme is one of the settings
        select_theme(cx.shared(), "");
        cx.emit(all_changed());
        Ok(())
    });

    r.app_edit("settings/set-binding", |app, args: SetBinding| {
        change_bindings(app, |keybinds, texts| set_binding(keybinds, texts, &args))
    });
    r.app_edit("settings/clear-bindings", |app, action: ActionOf| {
        change_bindings(app, |keybinds, _| match action.device {
            Device::Keyboard => clear(&mut keybinds.keys, find(&action.action)?, NO_KEY),
            Device::Mouse => clear(&mut keybinds.mouse, find(&action.action)?, NO_BUTTON),
        })
    });
    r.app_edit("settings/reset-bindings", |app, action: Option<ActionOf>| {
        change_bindings(app, |keybinds, _| {
            match action {
                None => *keybinds = Keybinds::default(),
                Some(ActionOf { device: Device::Keyboard, action }) => keybinds.keys.reset(find(&action)?),
                Some(ActionOf { device: Device::Mouse, action }) => keybinds.mouse.reset(find(&action)?),
            }
            Ok(())
        })
    });

    r.app_query("settings/languages", |app, (): ()| Ok(languages(&app.shared.get::<Localization>())));
    r.app_task("settings/select-language", |cx, name: String| {
        select_language(cx.shared(), &name);
        cx.emit(Event::LocaleChanged);
        Ok(())
    });

    r.app_task("settings/themes", |_, (): ()| {
        Ok(Themes { folder: Assets::path("Themes").display().to_string(), names: Theme::names() })
    });
    r.app_task("settings/select-theme", |cx, name: String| {
        if !name.is_empty() && !Theme::names().contains(&name) {
            return Err(AppError::not_found(format!("There is no theme {name}")));
        }
        select_theme(cx.shared(), &name);
        cx.emit(all_changed());
        Ok(())
    });
    r.app_edit("settings/set-theme-color", set_theme_color);
    r.app_task("settings/export-theme", |cx, args: ExportTheme| export_theme(cx.shared(), &args.name, args.overwrite));

    r.app_query("settings/cores", |_, (): ()| {
        Ok(std::thread::available_parallelism().map_or(1, |cores| u32::try_from(cores.get()).unwrap_or(u32::MAX)))
    });

    r.query("settings/param-choices", param_choices);
    r.task("settings/text-languages", |cx, (): ()| text_languages(&cx));
    r.task("settings/reload-param-meta", |cx, (): ()| reload_param_meta(&cx));
}

fn all_changed() -> Event {
    Event::SettingsChanged(SettingsChanged { keys: Vec::new() })
}

/// What the message is about. Both are saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
pub enum Saved {
    Preferences,
    Shortcuts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
pub enum Device {
    Keyboard,
    Mouse,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ActionOf {
    pub device: Device,
    /// A `KeybindId` or a `MousebindId`.
    pub action: String,
}

/// Puts what the user pressed in the place of one binding.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetBinding {
    pub action: String,
    /// Which of the action's bindings. The number of them adds one.
    pub index: u32,
    pub pressed: Pressed,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
pub enum Pressed {
    /// `KeyboardEvent.code`
    Key { code: String },
    /// `MouseEvent.button`
    Button { button: u8 },
}

const NO_KEY: i32 = 0;
const NO_BUTTON: i32 = 99;

fn change_bindings(app: &mut App, change: impl FnOnce(&mut Keybinds, &Localization) -> Result<()>) -> Result<()> {
    let texts = app.shared.get::<Localization>();
    app.shared.update(|keybinds: &mut Keybinds| change(keybinds, &texts))?;
    app.emit(all_changed());
    Ok(())
}

fn find<A: Action>(name: &str) -> Result<A> {
    A::parse(name).ok_or_else(|| AppError::invalid(format!("There is no shortcut {name}")))
}

fn set_binding(keybinds: &mut Keybinds, texts: &Localization, args: &SetBinding) -> Result<()> {
    let SetBinding { ref action, index, ctrl, shift, alt, .. } = *args;
    match &args.pressed {
        Pressed::Key { code } => {
            let key =
                key_from_code(code).ok_or_else(|| AppError::invalid(texts.format("INPUT_Unknown_Key", &[code])))?;
            put::<KeybindId>(&mut keybinds.keys, action, index, Binding { key, ctrl, shift, alt })
        }
        Pressed::Button { button } => {
            // The number in the file is that of the browser only for these
            if *button > 4 {
                return Err(AppError::invalid(format!("There is no mouse button {button}")));
            }
            let binding = Binding { key: i32::from(*button), ctrl, shift, alt };
            put::<MousebindId>(&mut keybinds.mouse, action, index, binding)
        }
    }
}

fn put<A: Action>(bindings: &mut Bindings<A>, action: &str, index: u32, binding: Binding) -> Result<()> {
    let action = find(action)?;
    let mut list = bindings.get(action).to_vec();
    match usize::try_from(index) {
        Ok(index) if index < list.len() => list[index] = binding,
        Ok(index) if index == list.len() => list.push(binding),
        _ => return Err(AppError::invalid(format!("There is no binding {index}"))),
    }
    bindings.set(action, list);
    Ok(())
}

/// `ClearBinding`: the default without its key, so that the modifiers are there again when a key is.
fn clear<A: Action>(bindings: &mut Bindings<A>, action: A, no_key: i32) -> Result<()> {
    let cleared = action.defaults().iter().map(|binding| Binding { key: no_key, ..*binding });
    bindings.set(action, cleared.collect());
    Ok(())
}

/// Something with a name that the user sees by its localization key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Named {
    /// What the setting holds.
    pub name: String,
    pub key: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Languages {
    /// The language of the program.
    pub selected: String,
    pub languages: Vec<Named>,
}

fn languages(localization: &Localization) -> Languages {
    let languages = localization.languages.iter();
    Languages {
        selected: localization.language.clone(),
        languages: languages.map(|language| Named { name: language.name.clone(), key: language.key.clone() }).collect(),
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Themes {
    pub folder: String,
    pub names: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ThemeColor {
    /// The C# name: `ImGui_MainBg`.
    pub name: String,
    /// Red, green, blue and opacity from 0 to 1.
    pub color: [f32; 4],
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExportTheme {
    pub name: String,
    /// Without it, a theme of that name is a `Conflict`.
    pub overwrite: bool,
}

/// The colours become the user's own, which Interface.json holds. The C# program writes them there too, but still has the
/// theme selected, so they are gone when it starts again.
fn set_theme_color(app: &mut App, args: ThemeColor) -> Result<()> {
    let ThemeColor { name, color } = args;
    if color.iter().any(|part| !(0.0..=1.0).contains(part)) {
        return Err(AppError::invalid(format!("{color:?} isn't a colour")));
    }
    // The same colour again changes nothing: a theme that is selected stays so
    if app.shared.get::<Theme>().color(&name) == Some(color) {
        return Ok(());
    }
    let known = app.shared.update(|theme: &mut Theme| {
        let known = theme.set_color(&name, color);
        if known {
            theme.name.clear();
        }
        known
    });
    if !known {
        return Err(AppError::invalid(format!("There is no colour {name}")));
    }
    app.shared.update(|settings: &mut Settings| settings.interface.Interface_Selected_Theme.clear());
    app.emit(all_changed());
    Ok(())
}

/// What some settings of the Param Editor can be, for the game of a project.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ParamChoices {
    pub annotation_languages: Vec<Named>,
    pub import_languages: Vec<Named>,
    /// The versions of the game that the param reloader knows. The setting is the place in this list.
    pub reloader_versions: Vec<String>,
}

fn param_choices(project: &Project, (): ()) -> Result<ParamChoices> {
    let assets = project.parts.get::<ParamAssets>()?;
    let named = |languages: &[ed_param::assets::Language]| {
        let named = languages.iter().map(|language| Named { name: language.name.clone(), key: language.key.clone() });
        named.collect()
    };
    Ok(ParamChoices {
        annotation_languages: named(&assets.annotation_languages),
        import_languages: named(&assets.row_name_languages),
        reloader_versions: assets.reloader_offsets.keys().cloned().collect(),
    })
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct FmgDescriptors {
    languages: Vec<FmgLanguage>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct FmgLanguage {
    language: String,
    language_key: String,
}

/// The languages of the game's texts.
fn text_languages(cx: &TaskContext) -> Result<Vec<Named>> {
    let game = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.descriptor.project_type))?;
    let file = Assets::path(&format!("FMG/{}/Fmg Descriptor Registry.json", game.folder()));
    let bytes = fs::read(&file).in_file(&file)?;
    let descriptors: FmgDescriptors = json::from_str(&json::decode(&bytes)).in_file(&file)?;
    let languages = descriptors.languages.into_iter();
    Ok(languages.map(|language| Named { name: language.language, key: language.language_key }).collect())
}

/// `ParamData.ReloadMeta`, after the setting that says whether the project has its own. The defs stay: the params that are
/// open were read with them.
fn reload_param_meta(cx: &TaskContext) -> Result<()> {
    // One after the other: each reads the settings as they are when it begins, so the last one has them right
    static RELOAD: Mutex<()> = Mutex::new(());
    let _only = RELOAD.lock();
    let model = cx.read(|project| {
        project.parts.get::<ParamAssets>()?;
        Ok(project.parts.get::<ProjectModel>()?.clone())
    })?;
    let (mut assets, warnings) = ParamAssets::load(&model, &cx.shared().get::<Settings>(), &text(cx.shared()));
    warnings.iter().for_each(log_warning);
    cx.edit(|project| {
        project.parts.get_mut::<ParamAssets>()?.meta = std::mem::take(&mut assets.meta);
        Ok(())
    })?;
    tracing::info!("{}", cx.shared().get::<Localization>().get("PARAM_Data_Reload_Param_Meta_PASS"));
    // The fields follow the settings
    cx.emit(all_changed());
    Ok(())
}
