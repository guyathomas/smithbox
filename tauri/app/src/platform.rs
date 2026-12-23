//! File dialogs, message boxes, the clipboard and the file manager.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::thread;

use arboard::Clipboard;
use parking_lot::Mutex;
use sb_contract::services::platform::{MessageOptions, PickOptions, Platform};
use sb_contract::{AppError, Host, InFile, Result, Shared};
use sb_core::app_host::{self, Window};
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath, MessageDialogBuilder, MessageDialogButtons};

use crate::window::current;

type Runtime = tauri::DynRuntime;

struct System {
    app: AppHandle,
    shared: Shared,
    /// On Linux the text is gone when this is dropped.
    clipboard: Mutex<Option<Clipboard>>,
}

struct Closing(AppHandle);

impl Window for Closing {
    fn close(&self) {
        self.0.exit(0);
    }
}

pub fn provide(app: &AppHandle, host: &Arc<Host>) {
    let system = System { app: app.clone(), shared: host.shared.clone(), clipboard: Mutex::default() };
    host.shared.provide::<dyn Platform>(Arc::new(system));
    host.shared.provide::<dyn Window>(Arc::new(Closing(app.clone())));
}

impl System {
    fn dialog(&self, options: &PickOptions) -> FileDialogBuilder<Runtime> {
        let mut dialog = self.app.dialog().file();
        if let Some(window) = current(&self.app) {
            dialog = dialog.set_parent(&window);
        }
        if let Some(title) = &options.title {
            dialog = dialog.set_title(title);
        }
        for filter in options.filters.iter().flatten() {
            let extensions: Vec<_> = filter.extensions.iter().map(String::as_str).collect();
            dialog = dialog.add_filter(&filter.name, &extensions);
        }
        let last = options.place.as_deref().and_then(|place| app_host::place(&self.shared, place));
        let folder = last.or_else(|| options.folder.as_ref().map(PathBuf::from).filter(|folder| folder.is_dir()));
        if let Some(folder) = folder {
            dialog = dialog.set_directory(folder);
        }
        if let Some(name) = &options.file_name {
            dialog = dialog.set_file_name(name);
        }
        dialog
    }

    fn chosen(&self, options: &PickOptions, path: Option<FilePath>) -> Result<Option<String>> {
        let Some(path) = path else { return Ok(None) };
        let path = path.into_path().map_err(|error| AppError::invalid(error.to_string()))?;
        if let Some(place) = &options.place {
            app_host::remember_place(&self.shared, place, &path);
        }
        let text = path.into_os_string().into_string();
        let text = text.map_err(|path| AppError::invalid(format!("{path:?} has a name that can't be used")))?;
        Ok(Some(text))
    }

    fn question(&self, options: &MessageOptions) -> MessageDialogBuilder<Runtime> {
        let dialog = self.app.dialog().message(&options.text);
        let dialog = dialog.title(options.title.as_deref().unwrap_or("Smithbox"));
        match current(&self.app) {
            Some(window) => dialog.parent(&window),
            None => dialog,
        }
    }

    fn clipboard<R>(
        &self,
        run: impl FnOnce(&mut Clipboard) -> std::result::Result<R, arboard::Error>,
    ) -> std::result::Result<R, arboard::Error> {
        let mut clipboard = self.clipboard.lock();
        if clipboard.is_none() {
            *clipboard = Some(Clipboard::new()?);
        }
        clipboard.as_mut().map_or(Err(arboard::Error::ClipboardNotSupported), run)
    }
}

impl Platform for System {
    fn pick_file(&self, options: &PickOptions) -> Result<Option<String>> {
        self.chosen(options, self.dialog(options).blocking_pick_file())
    }

    fn pick_files(&self, options: &PickOptions) -> Result<Option<Vec<String>>> {
        let Some(paths) = self.dialog(options).blocking_pick_files() else { return Ok(None) };
        paths.into_iter().map(|path| self.chosen(options, Some(path))).collect::<Result<Option<Vec<_>>>>()
    }

    fn pick_folder(&self, options: &PickOptions) -> Result<Option<String>> {
        self.chosen(options, self.dialog(options).blocking_pick_folder())
    }

    fn pick_save_path(&self, options: &PickOptions) -> Result<Option<String>> {
        self.chosen(options, self.dialog(options).blocking_save_file())
    }

    fn open_folder(&self, folder: &str) -> Result<()> {
        let folder = Path::new(folder);
        // A file would be opened with its program, or be started
        if !folder.is_absolute() || !folder.is_dir() {
            return Err(AppError::invalid("This isn't a folder").with_details(folder.display().to_string()));
        }
        start(show_folder(folder))
    }

    fn reveal_file(&self, file: &str) -> Result<()> {
        let file = Path::new(file);
        if !file.is_absolute() {
            return Err(AppError::invalid("This isn't a full path").with_details(file.display().to_string()));
        }
        file.symlink_metadata().in_file(file)?;
        start(show_file(file))
    }

    fn open_link(&self, url: &str) -> Result<()> {
        start(show_link(url))
    }

    fn message(&self, options: &MessageOptions) -> Result<()> {
        let accept = options.accept.clone();
        let buttons = accept.map_or(MessageDialogButtons::Ok, MessageDialogButtons::OkCustom);
        self.question(options).buttons(buttons).blocking_show();
        Ok(())
    }

    fn confirm(&self, options: &MessageOptions) -> Result<bool> {
        let buttons = match (&options.accept, &options.cancel) {
            (None, None) => MessageDialogButtons::OkCancel,
            (accept, cancel) => MessageDialogButtons::OkCancelCustom(
                accept.clone().unwrap_or_else(|| "OK".to_owned()),
                cancel.clone().unwrap_or_else(|| "Cancel".to_owned()),
            ),
        };
        Ok(self.question(options).buttons(buttons).blocking_show())
    }

    fn read_clipboard(&self) -> Result<String> {
        match self.clipboard(Clipboard::get_text) {
            // Empty, or something else than text
            Err(arboard::Error::ContentNotAvailable) => Ok(String::new()),
            result => result.map_err(clipboard_error),
        }
    }

    fn write_clipboard(&self, text: &str) -> Result<()> {
        self.clipboard(|clipboard| clipboard.set_text(text)).map_err(clipboard_error)
    }
}

fn clipboard_error(error: arboard::Error) -> AppError {
    AppError::new(sb_contract::ErrorCode::Io, "The clipboard can't be used").with_details(error.to_string())
}

/// Runs a program that shows something, and doesn't wait for its end.
fn start(mut command: Command) -> Result<()> {
    let mut child = command.spawn().in_file(Path::new(command.get_program()))?;
    // Otherwise what is left of it stays until the end of this program
    thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(windows)]
fn show_folder(folder: &Path) -> Command {
    use std::os::windows::process::CommandExt;

    // It takes neither slashes nor the quotes that `arg` would use
    let mut command = Command::new("explorer.exe");
    command.raw_arg(format!("\"{}\"", backslashes(folder)));
    command
}

#[cfg(windows)]
fn show_file(file: &Path) -> Command {
    use std::os::windows::process::CommandExt;

    let mut command = Command::new("explorer.exe");
    command.raw_arg(format!("/select,\"{}\"", backslashes(file)));
    command
}

/// No path that exists has a quote in it.
#[cfg(windows)]
fn backslashes(path: &Path) -> String {
    path.display().to_string().replace('/', "\\")
}

#[cfg(windows)]
fn show_link(url: &str) -> Command {
    // Unlike `explorer`, it takes every address
    let mut command = Command::new("rundll32.exe");
    command.arg("url.dll,FileProtocolHandler").arg(url);
    command
}

#[cfg(target_os = "macos")]
fn show_folder(folder: &Path) -> Command {
    // By itself `open` would start a folder that is a program
    let mut command = Command::new("open");
    command.args(["-a", "Finder"]).arg(folder);
    command
}

#[cfg(target_os = "macos")]
fn show_file(file: &Path) -> Command {
    let mut command = Command::new("open");
    command.arg("-R").arg(file);
    command
}

#[cfg(target_os = "macos")]
fn show_link(url: &str) -> Command {
    let mut command = Command::new("open");
    command.arg(url);
    command
}

#[cfg(not(any(windows, target_os = "macos")))]
fn show_folder(folder: &Path) -> Command {
    let mut command = Command::new("xdg-open");
    command.arg(folder);
    command
}

/// Its folder: there is no common way to select a file.
#[cfg(not(any(windows, target_os = "macos")))]
fn show_file(file: &Path) -> Command {
    show_folder(file.parent().unwrap_or(file))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn show_link(url: &str) -> Command {
    let mut command = Command::new("xdg-open");
    command.arg(url);
    command
}

/// The message box of the crash hook, without anything of Tauri, which may be what crashed.
#[cfg(windows)]
pub fn show_error(title: &str, text: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_SETFOREGROUND, MB_TASKMODAL};

    // SAFETY: both texts live until the box is closed.
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), MB_ICONERROR | MB_SETFOREGROUND | MB_TASKMODAL);
    }
}

#[cfg(target_os = "macos")]
pub fn show_error(title: &str, text: &str) {
    eprintln!("{title}\n{text}");
    const SCRIPT: [&str; 3] =
        ["on run texts", "display alert (item 1 of texts) message (item 2 of texts) as critical", "end run"];
    let mut command = Command::new("osascript");
    for line in SCRIPT {
        command.args(["-e", line]);
    }
    let _ = command.args([title, text]).status();
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn show_error(title: &str, text: &str) {
    eprintln!("{title}\n{text}");
}
