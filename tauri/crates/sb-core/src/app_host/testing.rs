//! For the tests of all crates, and for `headless`.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::services::platform::{MessageOptions, PickOptions, Platform};
use sb_contract::{AppError, Host, Result};
use sb_project::project_model::Descriptors;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{housekeeping, state};

/// Uses this folder instead of the user's app data, for settings, the project list and the layout. Nothing happens by itself then:
/// there are no threads, and no project is opened. Call [`save_state`](super::save_state) to have changes written.
pub fn start_in(host: &Arc<Host>, app_data: &Path) -> Result<()> {
    let configuration = app_data.join("Configuration");
    sb_settings::settings::load_from(&host.shared, &configuration);
    super::log::attach(host);
    super::load_trace::configure(&host.shared, vec![app_data.to_owned()]);
    super::keep::load(&host.shared, &configuration);
    state::load(host, Descriptors::in_folder(app_data.join("Projects")))
}

/// Saves the shown editor as if the interval of automatic saves was over.
pub fn auto_save(host: &Arc<Host>) {
    housekeeping::save_now(host, &host.shared);
}

/// A [`Platform`] that answers what it was told before. Give it with `shared.provide::<dyn Platform>(..)`.
#[derive(Default)]
pub struct ScriptedPlatform(Mutex<Script>);

#[derive(Default)]
struct Script {
    answers: VecDeque<PlatformAnswer>,
    calls: Vec<String>,
    clipboard: String,
}

/// The answer to one dialog, in the order they come up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum PlatformAnswer {
    /// To a dialog for files or folders. None: it was cancelled.
    Paths { paths: Vec<String> },
    /// To a question.
    Confirm { yes: bool },
}

impl ScriptedPlatform {
    pub fn answer(&self, answer: PlatformAnswer) {
        self.0.lock().answers.push_back(answer);
    }

    /// What was asked for since the last time, such as `pick_folder Choose a folder` or `open_link https://...`.
    pub fn take_calls(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().calls)
    }

    fn call(&self, call: String) {
        self.0.lock().calls.push(call);
    }

    fn paths(&self, name: &str, options: &PickOptions) -> Result<Option<Vec<String>>> {
        self.call(format!("{name} {}", options.title.as_deref().unwrap_or_default()));
        match self.0.lock().answers.pop_front() {
            Some(PlatformAnswer::Paths { paths }) => Ok(Some(paths).filter(|paths| !paths.is_empty())),
            other => Err(AppError::internal(format!("The test has no path for {name}, but {other:?}"))),
        }
    }

    fn path(&self, name: &str, options: &PickOptions) -> Result<Option<String>> {
        Ok(self.paths(name, options)?.and_then(|paths| paths.into_iter().next()))
    }
}

impl Platform for ScriptedPlatform {
    fn pick_file(&self, options: &PickOptions) -> Result<Option<String>> {
        self.path("pick_file", options)
    }
    fn pick_files(&self, options: &PickOptions) -> Result<Option<Vec<String>>> {
        self.paths("pick_files", options)
    }
    fn pick_folder(&self, options: &PickOptions) -> Result<Option<String>> {
        self.path("pick_folder", options)
    }
    fn pick_save_path(&self, options: &PickOptions) -> Result<Option<String>> {
        self.path("pick_save_path", options)
    }
    fn open_folder(&self, folder: &str) -> Result<()> {
        self.call(format!("open_folder {folder}"));
        Ok(())
    }
    fn reveal_file(&self, file: &str) -> Result<()> {
        self.call(format!("reveal_file {file}"));
        Ok(())
    }
    fn open_link(&self, url: &str) -> Result<()> {
        self.call(format!("open_link {url}"));
        Ok(())
    }
    fn message(&self, options: &MessageOptions) -> Result<()> {
        self.call(format!("message {}", options.text));
        Ok(())
    }
    fn confirm(&self, options: &MessageOptions) -> Result<bool> {
        self.call(format!("confirm {}", options.text));
        match self.0.lock().answers.pop_front() {
            Some(PlatformAnswer::Confirm { yes }) => Ok(yes),
            other => Err(AppError::internal(format!("The test has no answer to a question, but {other:?}"))),
        }
    }
    fn read_clipboard(&self) -> Result<String> {
        Ok(self.0.lock().clipboard.clone())
    }
    fn write_clipboard(&self, text: &str) -> Result<()> {
        text.clone_into(&mut self.0.lock().clipboard);
        Ok(())
    }
}
