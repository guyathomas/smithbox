//! Windowless equivalent of RenderSnapshotAutomation. The normal executable
//! and the headless harness both use this entry point before opening a page.
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use sb_contract::{AppError, Descriptor, Host, InFile, ProjectType, Result, Shared, TaskContext};
use sb_project::{project_model::ProjectModel, vfs::english};
use sb_settings::Settings;

use super::{
    files::{Automation, Folder},
    output::SnapshotReport,
    render,
    sets::{self, SnapshotPlan},
};
use crate::model_core;

const ALL: &str = "DES,DS1,DS1R,DS2,DS2S,DS3,BB,SDT,ER,AC6,NR,DB_NT,DB";

#[derive(Debug)]
struct Options {
    games: Vec<String>,
    root: PathBuf,
    data: PathBuf,
    oracle: bool,
    set: Option<PathBuf>,
}

fn game_id(id: &str) -> String {
    id.trim().replace('-', "_").to_ascii_uppercase()
}

impl Options {
    fn read(args: &[OsString]) -> Result<Option<Self>> {
        let key = |flag: &str| args.iter().position(|a| a == flag);
        let oracle = key("--render-snapshots").is_none();
        if oracle && key("--material-oracle").is_none() {
            return Ok(None);
        }
        let value = |flag: &str| -> Result<Option<&OsString>> {
            let Some(index) = key(flag) else { return Ok(None) };
            args.get(index + 1)
                .filter(|a| !a.is_empty() && !a.to_string_lossy().starts_with("--"))
                .map(Some)
                .ok_or_else(|| AppError::invalid(format!("{flag} needs a value.")))
        };
        let list = value(if oracle { "--material-oracle" } else { "--render-snapshots" })?
            .and_then(|s| s.to_str())
            .ok_or_else(|| AppError::invalid("Expected a comma separated game list."))?;
        let list = if list.eq_ignore_ascii_case("all") { ALL } else { list };
        let games: Vec<_> = list.split(',').map(game_id).filter(|s| !s.is_empty()).collect();
        if games.is_empty() {
            return Err(AppError::invalid("Give one or more games to capture."));
        }
        let root = value("--snapshot-root")?
            .map(PathBuf::from)
            .ok_or_else(|| AppError::invalid("Provide --snapshot-root with the output folder."))?;
        let root = std::path::absolute(&root).in_file(&root)?;
        let data = value("--game-data")?
            .map(PathBuf::from)
            .unwrap_or_else(|| root.parent().unwrap_or(&root).join("game_data.txt"));
        Ok(Some(Self { games, data, root, oracle, set: value("--oracle-set")?.map(PathBuf::from) }))
    }

    fn project(&self, game: ProjectType, data: &str, root: &Folder) -> Result<Descriptor> {
        let path = game_path(data, game)
            .ok_or_else(|| AppError::not_found(format!("No path for {game} in {}", self.data.display())))?;
        let path = data_root(&path);
        if !path.is_dir() {
            return Err(AppError::not_found(format!("The data folder {} doesn't exist.", path.display())));
        }
        let project = root.child(".projects")?.child(game.folder())?;
        Ok(Descriptor {
            project_type: game,
            project_name: format!("Render Snapshots {game}"),
            project_path: project.path.display().to_string(),
            data_path: path.display().to_string(),
            enable_model_editor: true,
            enable_material_editor: true,
            enable_param_editor: true,
            ..Descriptor::default()
        })
    }

    fn game(&self, host: &Arc<Host>, game: ProjectType, data: &str, root: &Folder) -> Result<SnapshotReport> {
        let path = if self.oracle {
            self.set.clone().unwrap_or_else(|| root.path.join("sets").join(format!("{game}.json")))
        } else {
            sets::source(game)
        };
        let plan = SnapshotPlan::read(game, &path, self.oracle)?;
        let descriptor = self.project(game, data, root)?;
        let id = host.add_project(|project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        })?;
        let result = (|| {
            let cx = TaskContext::detached(host, Some(id));
            if let Some(editor) = host.shared.editor("material") {
                editor.load(&cx)?;
            }
            // Parameter lighting and environment selection are optional, as
            // they are when the interactive Model Editor is opened alone.
            let params = host.shared.editor("param").filter(|_| !self.oracle);
            if let Some(Err(error)) = params.map(|editor| editor.load(&cx)) {
                tracing::warn!(%error,"Snapshot lighting lacks optional parameters");
            }
            model_core::load(&cx)?;
            let source = cx.read(model_core::Source::of)?;
            root.check()?;
            render::run(&cx, source, &root.path, &plan)
        })();
        host.close_project(id, |_| Ok(()))?;
        result
    }

    fn run(&self, host: &Arc<Host>) -> Result<u8> {
        let data = fs::read_to_string(&self.data).in_file(&self.data)?;
        let mut log = Automation::open(&self.root, &self.data, self.set.as_deref())?;
        log.line(format_args!(
            "{} automation: {} into {}, game data from {}",
            if self.oracle { "Material oracle" } else { "Render snapshot" },
            self.games.join(", "),
            self.root.display(),
            self.data.display()
        ))?;
        let mut failed = 0;
        for name in &self.games {
            log.line(format_args!("{name}: loading"))?;
            match name.parse().and_then(|game| self.game(host, game, &data, &log.root)) {
                Ok(report) => {
                    let mut count = 0;
                    for entry in &report.results {
                        if entry.outcome != "ok" {
                            count += 1;
                            log.line(format_args!("{name}: {} - {}", entry.image, entry.outcome))?;
                        }
                    }
                    if count != 0 {
                        failed += 1;
                    }
                    log.line(format_args!(
                        "{name}: captured {} of {} into {}",
                        report.results.len() - count,
                        report.results.len(),
                        report.folder
                    ))?;
                }
                Err(error) => {
                    failed += 1;
                    log.line(format_args!("{name}: skipped, {error}"))?;
                }
            }
        }
        log.line(format_args!("Done. {failed} game(s) with errors."))?;
        Ok(u8::from(failed != 0))
    }
}

fn game_path(data: &str, game: ProjectType) -> Option<PathBuf> {
    data.trim_start_matches('\u{feff}').lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        let value = value.trim().trim_matches('"').trim();
        (!value.is_empty() && game_id(key) == game.folder()).then(|| PathBuf::from(value))
    })
}

fn data_root(root: &Path) -> PathBuf {
    ["", "dvdroot_ps4", "Loose/dvdroot_ps4", "Loose"]
        .into_iter()
        .map(|suffix| root.join(suffix))
        .find(|candidate| ["map", "model", "chr"].iter().any(|child| candidate.join(child).is_dir()))
        .unwrap_or_else(|| root.to_owned())
}

/// Returns None if the program was invoked normally. Capture runs never
/// start a desktop window, editor server, recent-project entry or settings save.
pub fn capture(args: impl Iterator<Item = OsString>, host: fn(Shared) -> Arc<Host>) -> Option<u8> {
    let options = Options::read(&args.collect::<Vec<_>>());
    let result = options.and_then(|options| {
        let Some(options) = options else { return Ok(None) };
        let shared = Shared::default();
        sb_settings::load_all(&shared);
        shared.update::<Settings, _>(|s| s.viewport.Viewport_Render_Mode = 1);
        options.run(&host(shared)).map(Some)
    });
    match result {
        Ok(code) => code,
        Err(error) => {
            eprintln!("Model capture failed. {error}");
            Some(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(args: &[&str]) -> Result<Option<Options>> {
        Options::read(&args.iter().map(OsString::from).collect::<Vec<_>>())
    }
    #[test]
    fn normal_and_automation_arguments_are_separate() {
        assert!(parse(&["--demo"]).unwrap().is_none());
        assert!(parse(&["--render-snapshots", "ER"]).is_err());
        assert!(parse(&["--material-oracle", "--snapshot-root", "results"]).is_err());
        let run = parse(&["--snapshot-root", "results", "--render-snapshots", "er, db-nt"]).unwrap().unwrap();
        assert_eq!(run.games, ["ER", "DB_NT"]);
        assert_eq!(run.data, run.root.parent().unwrap().join("game_data.txt"));
        assert!(!run.oracle);
        let run = parse(&["--material-oracle", "all", "--snapshot-root", "images", "--oracle-set", "set.json"])
            .unwrap()
            .unwrap();
        assert_eq!(run.games.len(), ProjectType::GAMES.len());
        assert!(run.oracle);
        assert_eq!(run.set.unwrap(), PathBuf::from("set.json"));
        assert!(run.games.iter().all(|g| g.parse::<ProjectType>().is_ok()));
    }
    #[test]
    fn paths_may_contain_drives_quotes_and_whitespace() {
        let data = "\u{feff}ER: \"C:\\Files\\Game\"\r\n db-nt: /media/db\n";
        assert_eq!(game_path(data, ProjectType::ER), Some(PathBuf::from("C:\\Files\\Game")));
        assert_eq!(game_path(data, ProjectType::DB_NT), Some(PathBuf::from("/media/db")));
        assert_eq!(game_path(data, ProjectType::DB), None);
    }
}
