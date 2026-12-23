use std::sync::Arc;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::registry::Registry;
use crate::{AppError, Result, TaskContext};

/// What the operating system does for the program. Implemented in `app` and, with prepared answers, for tests; the
/// package is core-app-host. The methods wait for the user, so call them in a task only.
pub trait Platform: Send + Sync {
    /// `None` when the user cancels, here and in the next three.
    fn pick_file(&self, options: &PickOptions) -> Result<Option<String>>;
    fn pick_files(&self, options: &PickOptions) -> Result<Option<Vec<String>>>;
    fn pick_folder(&self, options: &PickOptions) -> Result<Option<String>>;
    fn pick_save_path(&self, options: &PickOptions) -> Result<Option<String>>;

    /// Shows a folder in the file manager. Must refuse a path that isn't a folder, as the page can ask for any.
    fn open_folder(&self, folder: &str) -> Result<()>;
    /// Shows a file in the file manager.
    fn reveal_file(&self, file: &str) -> Result<()>;
    /// Opens the browser. The command lets only `http` and `https` through.
    fn open_link(&self, url: &str) -> Result<()>;

    /// A message box of the system, for when the page can't show one.
    fn message(&self, options: &MessageOptions) -> Result<()>;
    /// True when the user agrees.
    fn confirm(&self, options: &MessageOptions) -> Result<bool>;

    fn read_clipboard(&self) -> Result<String>;
    fn write_clipboard(&self, text: &str) -> Result<()>;
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(optional_fields)]
pub struct PickOptions {
    pub title: Option<String>,
    pub filters: Option<Vec<FileFilter>>,
    /// The folder to begin in.
    pub folder: Option<String>,
    /// A name for this kind of choice: the dialog begins where it was left the last time, before `folder`.
    pub place: Option<String>,
    /// The suggested name of a file to save.
    pub file_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FileFilter {
    pub name: String,
    /// Without the dot.
    pub extensions: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(optional_fields)]
pub struct MessageOptions {
    pub title: Option<String>,
    #[ts(optional = false)]
    pub text: String,
    /// The buttons, when they aren't OK and Cancel.
    pub accept: Option<String>,
    pub cancel: Option<String>,
}

fn platform(cx: &TaskContext) -> Result<Arc<dyn Platform>> {
    cx.shared().service::<dyn Platform>().ok_or_else(|| AppError::unsupported("This isn't available here"))
}

pub fn register(r: &mut Registry) {
    r.app_task("platform/pick-file", |cx, options: PickOptions| platform(&cx)?.pick_file(&options));
    r.app_task("platform/pick-files", |cx, options: PickOptions| platform(&cx)?.pick_files(&options));
    r.app_task("platform/pick-folder", |cx, options: PickOptions| platform(&cx)?.pick_folder(&options));
    r.app_task("platform/pick-save-path", |cx, options: PickOptions| platform(&cx)?.pick_save_path(&options));
    r.app_task("platform/open-folder", |cx, folder: String| platform(&cx)?.open_folder(&folder));
    r.app_task("platform/reveal-file", |cx, file: String| platform(&cx)?.reveal_file(&file));
    r.app_task("platform/open-link", |cx, url: String| {
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err(AppError::invalid("This isn't a web address").with_details(url));
        }
        platform(&cx)?.open_link(&url)
    });
    r.app_task("platform/message", |cx, options: MessageOptions| platform(&cx)?.message(&options));
    r.app_task("platform/confirm", |cx, options: MessageOptions| platform(&cx)?.confirm(&options));
    r.app_task("platform/read-clipboard", |cx, (): ()| platform(&cx)?.read_clipboard());
    r.app_task("platform/write-clipboard", |cx, text: String| platform(&cx)?.write_clipboard(&text));
}
