//! The capture mode (`McpCaptureMode.cs`): the program without a window, with a temporary project that has the game's own
//! data. Edits are on and nothing is ever saved, so tools can be tried out on a real game.
//!
//! `--mcp-capture <GAME> --game-data <file> [--mcp-port <port>] [--mcp-root <folder>] [--mcp-idle-minutes <n>]
//! [--mcp-allow-file-access]`

use std::env;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use chrono::Local;
use parking_lot::Mutex;
use sb_contract::{Call, Descriptor, Host, ProjectType, Result, Shared, TaskId, TaskState};
use sb_core::app_host::{testing, Version};
use sb_project::project_model::{new_descriptor, Descriptors};
use serde_json::json;

use super::catalog::ToolSource;
use super::server;
use super::tool::{Hints, Tool};

const PORT: u16 = 22731;
const IDLE_MINUTES: f64 = 30.0;
const LOAD_TIMEOUT: Duration = Duration::from_secs(600);
const APP_DATA: &str = "SMITHBOX_APP_DATA";
const SETTINGS: &str = "Configuration/Configuration.json";

/// A shared value. The settings of the MCP server don't count while it is active.
#[derive(Clone, Default)]
pub(super) struct CaptureMode {
    pub active: bool,
    pub port: u16,
    pub allow_file_access: bool,
    pub state: State,
    activity: Arc<Activity>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum State {
    #[default]
    Starting,
    Loading,
    Ready,
    ShuttingDown,
}

impl State {
    /// As in the C# program.
    pub fn name(self) -> &'static str {
        match self {
            Self::Starting => "Starting",
            Self::Loading => "Loading",
            Self::Ready => "Ready",
            Self::ShuttingDown => "ShuttingDown",
        }
    }
}

#[derive(Default)]
struct Activity {
    last_call: Mutex<Option<Instant>>,
    shutdown: OnceLock<Sender<()>>,
}

impl CaptureMode {
    /// A tool was called, so the program isn't idle.
    pub fn note_activity(&self) {
        *self.activity.last_call.lock() = Some(Instant::now());
    }

    fn idle(&self) -> Duration {
        self.activity.last_call.lock().map_or(Duration::ZERO, |last| last.elapsed())
    }

    fn shut_down(&self) {
        if let Some(shutdown) = self.activity.shutdown.get() {
            // Fails when it is shutting down already
            let _ = shutdown.send(());
        }
    }
}

/// The tool that is only there in this mode.
pub(super) struct Shutdown;

impl ToolSource for Shutdown {
    fn group(&self) -> Option<&'static str> {
        None
    }

    fn tools(&self) -> Vec<Tool> {
        vec![Tool::new(
            "shutdown",
            "Close Smithbox (capture mode)",
            "Closes this headless Smithbox (started with --mcp-capture): unloads its temporary project, discarding any \
            edits (nothing is ever saved in this mode), and exits.",
            Hints::DESTRUCTIVE,
        )
        .runs(|call| {
            call.host().shared.get::<CaptureMode>().shut_down();
            Ok(json!({ "closing": true }))
        })]
    }
}

#[derive(Debug, PartialEq)]
struct Options {
    game: String,
    game_data: Option<PathBuf>,
    port: u16,
    root: PathBuf,
    idle: Duration,
    allow_file_access: bool,
}

/// `None` when the capture mode isn't asked for.
fn parse(arguments: &[String]) -> Option<Result<Options, String>> {
    let position = |name: &str| arguments.iter().position(|argument| argument.eq_ignore_ascii_case(name));
    let value = |name: &str| position(name).and_then(|index| arguments.get(index + 1)).map(String::as_str);
    position("--mcp-capture")?;
    let options = || {
        let game = value("--mcp-capture").filter(|game| !game.trim().is_empty() && !game.starts_with("--"));
        let game = game.ok_or("--mcp-capture needs the game, such as ER")?.trim().replace('-', "_").to_uppercase();
        let port = match value("--mcp-port") {
            None => PORT,
            Some(text) => text.parse().ok().filter(|port| *port > 0).ok_or(format!("Invalid port '{text}'."))?,
        };
        let minutes = match value("--mcp-idle-minutes") {
            None => IDLE_MINUTES,
            Some(text) => {
                let minutes = text.parse::<f64>().ok().filter(|minutes| *minutes > 0.0 && *minutes < 1e6);
                minutes.ok_or(format!("Invalid number of minutes '{text}'."))?
            }
        };
        let root = value("--mcp-root").map(PathBuf::from);
        let root = root.unwrap_or_else(|| env::temp_dir().join("Smithbox MCP Capture"));
        Ok(Options {
            game,
            game_data: value("--game-data").map(PathBuf::from),
            port,
            root: std::path::absolute(&root).map_err(|error| format!("{}: {error}", root.display()))?,
            idle: Duration::from_secs_f64(minutes * 60.0),
            allow_file_access: position("--mcp-allow-file-access").is_some(),
        })
    };
    Some(options())
}

/// `mcp-capture.log`: how it goes, for whoever started it.
struct Progress(File);

impl Progress {
    fn write(&mut self, line: &str) {
        let line = format!("{} {line}", Local::now().format("%H:%M:%S"));
        // There is nowhere to say that this failed
        let _ = writeln!(std::io::stdout(), "{line}");
        let _ = writeln!(self.0, "{line}");
    }
}

/// Before there is a log.
fn say(text: &str) {
    let _ = writeln!(std::io::stderr(), "{text}");
}

/// Runs the capture mode if the command line, `env::args_os().skip(1)`, asks for it, and gives the exit code of the
/// program at its end. Call it before anything of the user is loaded and before other threads run, because it sets
/// `SMITHBOX_APP_DATA`. `host` makes the host with all commands.
pub fn capture(
    arguments: impl Iterator<Item = OsString>,
    version: &str,
    host: impl FnOnce(Shared) -> Arc<Host>,
) -> Option<u8> {
    let arguments: Vec<_> = arguments.map(|argument| argument.to_string_lossy().into_owned()).collect();
    let options = match parse(&arguments)? {
        Ok(options) => options,
        Err(message) => {
            say(&message);
            return Some(2);
        }
    };
    let folder = &options.root;
    let log = fs::create_dir_all(folder).and_then(|()| File::create(folder.join("mcp-capture.log")));
    let mut progress = match log {
        Ok(file) => Progress(file),
        Err(error) => {
            say(&format!("{}: {error}", folder.display()));
            return Some(2);
        }
    };
    let game_data = options.game_data.as_ref().map_or("(none given)".to_owned(), |file| file.display().to_string());
    progress.write(&format!(
        "MCP capture mode: {}, port {}, game data from {game_data}, idle timeout {} min, file access {}",
        options.game,
        options.port,
        options.idle.as_secs_f64() / 60.0,
        if options.allow_file_access { "on" } else { "off" }
    ));
    let code = match run(&options, version, host, &mut progress) {
        Ok(is_fine) => u8::from(!is_fine),
        Err(error) => {
            progress.write(&format!("Failed: {error}"));
            1
        }
    };
    progress.write("Done");
    Some(code)
}

/// Gives whether the project could be opened.
fn run(
    options: &Options,
    version: &str,
    host: impl FnOnce(Shared) -> Arc<Host>,
    progress: &mut Progress,
) -> Result<bool> {
    let app_data = options.root.join(".app");
    // As the user has them. From here on the user's folder isn't touched, not even by a crash log
    let settings = user_settings().and_then(|file| fs::read(file).ok()).unwrap_or_else(|| b"{}".to_vec());
    fs::create_dir_all(app_data.join("Configuration"))?;
    fs::write(app_data.join(SETTINGS), settings)?;
    env::set_var(APP_DATA, &app_data);

    let project = temporary_project(options);
    if let Ok(project) = &project {
        fs::create_dir_all(&project.project_path)?;
        Descriptors::in_folder(app_data.join("Projects")).save(project)?;
    }
    let host = host(Shared::default());
    let shared = &host.shared;
    testing::start_in(&host, &app_data)?;
    shared.update(|current: &mut Version| current.0 = version.to_owned());

    let (sender, shutdown) = channel();
    shared.update(|mode: &mut CaptureMode| {
        let activity = Activity { last_call: Mutex::new(Some(Instant::now())), shutdown: sender.into() };
        *mode = CaptureMode {
            active: true,
            port: options.port,
            allow_file_access: options.allow_file_access,
            state: State::Starting,
            activity: Arc::new(activity),
        };
    });
    let server = server::launch(&host, version);
    // Nobody could call `shutdown` then
    if let Some(error) = server.wait_until_started() {
        progress.write(&error);
        return Ok(false);
    }

    let set_state = |state: State| shared.update(|mode: &mut CaptureMode| mode.state = state);
    let game = &options.game;
    let mut loading = None;
    match project {
        Ok(project) => {
            progress.write(&format!("{game}: loading {}", project.data_path));
            set_state(State::Loading);
            loading = Some((open(&host, &project.project_guid)?, Instant::now()));
        }
        Err(reason) => {
            progress.write(&format!("{game}: {reason}. The server stays up without a project until shutdown."));
            set_state(State::Ready);
        }
    }
    let mut is_open = false;
    loop {
        match shutdown.recv_timeout(Duration::from_millis(200)) {
            Err(RecvTimeoutError::Timeout) => {}
            _ => {
                progress.write("Shutdown requested");
                break;
            }
        }
        if shared.get::<CaptureMode>().idle() > options.idle {
            let minutes = options.idle.as_secs_f64() / 60.0;
            progress.write(&format!("No tool call for {minutes} minutes: closing"));
            break;
        }
        let Some((task, start)) = loading else { continue };
        let state = shared.tasks().list().into_iter().find(|info| info.id == task).map(|info| info.state);
        let result = match state {
            Some(state) if !state.is_finished() && start.elapsed() < LOAD_TIMEOUT => continue,
            Some(TaskState::Done) => {
                let seconds = start.elapsed().as_secs();
                is_open = true;
                format!("ready in {:02}:{:02}", seconds / 60, seconds % 60)
            }
            Some(state) if !state.is_finished() => {
                let _ = shared.tasks().cancel(task);
                "the project load timed out".to_owned()
            }
            _ => "the project failed to load (see get_recent_logs)".to_owned(),
        };
        progress.write(&format!("{game}: {result}"));
        set_state(State::Ready);
        loading = None;
    }
    set_state(State::ShuttingDown);
    if let Some((task, _)) = loading {
        let _ = shared.tasks().cancel(task);
    }
    // The answer to `shutdown` goes out first
    std::thread::sleep(Duration::from_millis(300));
    server.stop();
    Ok(is_open)
}

/// Where they are, if there are any. `AppData` isn't asked, because it would copy the folder of Smithbox 2, for good.
fn user_settings() -> Option<PathBuf> {
    if let Some(folder) = env::var_os(APP_DATA).filter(|folder| !folder.is_empty()) {
        return Some(Path::new(&folder).join(SETTINGS));
    }
    let smithbox = local_app_data()?.join("Smithbox");
    // Those of Smithbox 2, as long as version 3 was never started
    let root = Some(smithbox.join("v3")).filter(|root| root.is_dir()).unwrap_or(smithbox);
    Some(root.join(SETTINGS))
}

/// What `AppData` takes for it.
fn local_app_data() -> Option<PathBuf> {
    if cfg!(windows) {
        return env::var_os("LOCALAPPDATA").map(PathBuf::from);
    }
    if cfg!(target_os = "macos") {
        return Some(env::home_dir()?.join("Library/Application Support"));
    }
    let folder = env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|folder| folder.is_absolute());
    folder.or_else(|| Some(env::home_dir()?.join(".local/share")))
}

fn open(host: &Arc<Host>, guid: &str) -> Result<TaskId> {
    let args = json!({ "guid": guid });
    let answer = host.call(Call { name: "project/open".to_owned(), project: None, args })?;
    Ok(serde_json::from_str(&answer.into_json()?)?)
}

/// In a folder of its own, so that it shows the game's data and nothing that a mod changed.
fn temporary_project(options: &Options) -> Result<Descriptor, String> {
    let game: ProjectType = options.game.parse().map_err(|_| "unknown game")?;
    let file = options.game_data.as_deref();
    let folder = file.and_then(|file| data_folder(file, &options.game)).ok_or_else(|| {
        let file = file.map_or("(no --game-data given)".to_owned(), |file| file.display().to_string());
        format!("no path for it in {file}")
    })?;
    let folder = resolve_data_folder(&folder);
    if !folder.is_dir() {
        return Err(format!("the data folder {} doesn't exist", folder.display()));
    }
    Ok(Descriptor {
        // The same each time, so that the list of this mode has each game once
        project_guid: format!("00000000-0000-0000-0000-{:012}", game.number()),
        project_name: format!("MCP Capture {}", options.game),
        project_path: options.root.join(".projects").join(&options.game).display().to_string(),
        data_path: folder.display().to_string(),
        project_type: game,
        ..new_descriptor()
    })
}

/// From a file with lines like `ER: C:\Games\ELDEN RING\Game`.
fn data_folder(file: &Path, game: &str) -> Option<PathBuf> {
    let text = fs::read_to_string(file).ok()?;
    let mut lines = text.trim_start_matches('\u{FEFF}').lines().filter_map(|line| line.split_once(':'));
    let (_, folder) = lines.find(|(name, _)| name.trim().eq_ignore_ascii_case(game))?;
    Some(folder.trim().trim_matches('"').trim().into())
}

/// The data can be further down: `Loose/dvdroot_ps4` of Bloodborne.
fn resolve_data_folder(root: &Path) -> PathBuf {
    let candidates =
        [root.to_owned(), root.join("dvdroot_ps4"), root.join("Loose").join("dvdroot_ps4"), root.join("Loose")];
    let has_data = |folder: &PathBuf| ["map", "model", "chr"].iter().any(|name| folder.join(name).is_dir());
    candidates.into_iter().find(has_data).unwrap_or_else(|| root.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(line: &str) -> Option<Result<Options, String>> {
        parse(&line.split(' ').map(str::to_owned).collect::<Vec<_>>())
    }

    #[test]
    fn the_command_line() {
        assert_eq!(options("--port 1 --mcp-port 5"), None);
        let found = options("--MCP-Capture ds2-s").unwrap().unwrap();
        assert_eq!((found.game.as_str(), found.port, found.allow_file_access), ("DS2_S", 22731, false));
        assert_eq!((found.game_data, found.idle), (None, Duration::from_secs(1800)));
        assert!(found.root.ends_with("Smithbox MCP Capture") && found.root.is_absolute());
        let line = "--mcp-capture ER --game-data a.txt --mcp-port 7 --mcp-idle-minutes 0.5 --mcp-allow-file-access";
        let found = options(line).unwrap().unwrap();
        assert_eq!((found.port, found.idle, found.allow_file_access), (7, Duration::from_secs(30), true));
        for wrong in [
            "--mcp-capture",
            "--mcp-capture --game-data",
            "--mcp-capture ER --mcp-port 0",
            "--mcp-capture ER --mcp-port 65536",
            "--mcp-capture ER --mcp-idle-minutes 0",
            "--mcp-capture ER --mcp-idle-minutes NaN",
        ] {
            assert!(options(wrong).unwrap().is_err(), "{wrong}");
        }
    }
}
