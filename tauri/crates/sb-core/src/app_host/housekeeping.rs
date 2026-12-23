//! What happens by itself: settings and descriptors are written once a second (`ConfigFiles.SaveChanged`), and the shown
//! editor is saved every few minutes (`ProjectEntry.PerformAutoSave`).

use std::collections::HashMap;
use std::sync::{Arc, Weak};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use sb_contract::{ErrorCode, Host, ProjectId, SaveScope, Shared, TaskContext};
use sb_edit::automatic_save;
use sb_settings::{Localization, Settings};

use super::crash::guarded;
use super::projects::Editors;
use super::{files, save_state, Projects};

pub(super) fn start(host: &Arc<Host>) {
    let host = Arc::downgrade(host);
    let started = thread::Builder::new().name("housekeeping".to_owned()).spawn(move || run(&host));
    if let Err(error) = started {
        tracing::error!("Settings are only saved at the end: {error}");
    }
}

fn run(host: &Weak<Host>) {
    let mut saves = AutoSaves::default();
    loop {
        thread::sleep(Duration::from_secs(1));
        let Some(host) = host.upgrade() else { return };
        guarded(|| save_state(&host.shared));
        guarded(|| saves.check(&host, Instant::now()));
    }
}

#[derive(Default)]
pub(super) struct AutoSaves {
    /// When the interval of each project began.
    since: HashMap<ProjectId, Instant>,
    running: Option<JoinHandle<()>>,
}

impl AutoSaves {
    /// Only the selected project is saved, and of it only the editor that was shown last. The save runs on another
    /// thread, which is returned for tests.
    pub fn check(&mut self, host: &Arc<Host>, now: Instant) -> Option<&JoinHandle<()>> {
        let settings = host.shared.get::<Settings>();
        let interval = settings.project.Project_Automatic_Save_Interval;
        self.since.retain(|project, _| host.is_open(*project));
        let project = host.shared.get::<Projects>().selected?;
        let since = *self.since.entry(project).or_insert(now);
        // Not a number, zero and less mean never
        let interval = Duration::try_from_secs_f32(interval.trunc()).ok().filter(|interval| !interval.is_zero())?;
        if now.saturating_duration_since(since) < interval {
            return None;
        }
        if self.running.as_ref().is_some_and(|running| !running.is_finished()) {
            return None;
        }
        self.since.insert(project, now);
        if !settings.project.Project_Enable_Automatic_Save {
            return None;
        }
        let host = host.clone();
        self.running = Some(thread::spawn(move || {
            if guarded(|| save(&host, project, &settings)).is_none() {
                tracing::error!("{}", host.shared.get::<Localization>().get("PROJECT_Setup_AutoSave_Failed"));
            }
        }));
        self.running.as_ref()
    }
}

fn save(host: &Arc<Host>, project: ProjectId, settings: &Settings) {
    let cx = TaskContext::detached(host, Some(project));
    let shown = cx.read(|project| Ok(project.parts.get::<Editors>()?.shown));
    let Some((editor, scope)) = shown.ok().flatten().and_then(|(id, view)| what(id, view, settings)) else { return };
    let Some(editor) = host.shared.editor(editor) else { return };
    // Under the lock only for the question
    let unsaved = cx.read(|project| Ok(files::unsaved(project)));
    if !unsaved.is_ok_and(|files| files.iter().any(|file| file.editor == editor.id())) {
        return;
    }
    let localization = host.shared.get::<Localization>();
    tracing::info!("{}", localization.get("PROJECT_Setup_AutoSave_Triggered"));
    match automatic_save(|| editor.save(&cx, scope)) {
        Ok(report) => files::log(&report),
        // The project was closed before the save began
        Err(error) if error.code == ErrorCode::Cancelled => {}
        Err(error) => {
            let message = localization.get("PROJECT_Setup_AutoSave_Failed");
            tracing::error!(details = error.details.as_deref().unwrap_or_default(), "{message}\n{error}");
        }
    }
}

/// What is saved while this editor is shown. Editors that aren't here are never saved by themselves.
fn what(shown: &'static str, view: Option<u32>, settings: &Settings) -> Option<(&'static str, SaveScope)> {
    let project = &settings.project;
    let (editor, enabled, everything) = match shown {
        "map" => (
            "map",
            project.Project_Automatic_Save_Include_Map_Editor && settings.map_editor.MapEditor_Allow_Automatic_Save,
            false,
        ),
        "model" => (
            "model",
            project.AutomaticSave_ModelEditor && settings.model_editor.ModelEditor_Allow_Automatic_Save,
            false,
        ),
        // The Projectile Editor edits params too. FaceGen does as well, but what it changed is only saved by the user
        "param" | "projectile" => (
            "param",
            project.Project_Automatic_Save_Include_Param_Editor
                && settings.param_editor.ParamEditor_Allow_Automatic_Save,
            true,
        ),
        "text" => (
            "text",
            project.Project_Automatic_Save_Include_Text_Editor && settings.text_editor.TextEditor_Allow_Automatic_Save,
            true,
        ),
        "gparam" => (
            "gparam",
            project.Project_Automatic_Save_Include_Gparam_Editor
                && settings.gparam_editor.GparamEditor_Allow_Automatic_Save,
            false,
        ),
        "material" => (
            "material",
            project.Project_Automatic_Save_Include_Material_Editor
                && settings.material_editor.MaterialEditor_Allow_Automatic_Save,
            false,
        ),
        "hkx" => ("hkx", settings.havok_editor.HavokEditor_Allow_Automatic_Save, true),
        "fx" => ("fx", settings.fx_editor.FxEditor_Allow_Automatic_Save, true),
        "behavior" => ("behavior", settings.behavior_editor.BehaviorEditor_Allow_Automatic_Save, false),
        "emevd" => ("emevd", settings.emevd_editor.EmevdEditor_Allow_Automatic_Save, false),
        _ => return None,
    };
    let scope = view.filter(|_| !everything).map_or(SaveScope::All, |view| SaveScope::Current { view });
    enabled.then_some((editor, scope))
}

/// For tests, which can't wait for the interval.
pub(super) fn save_now(host: &Arc<Host>, shared: &Shared) {
    if let Some(project) = shared.get::<Projects>().selected {
        guarded(|| save(host, project, &shared.get::<Settings>()));
    }
}
