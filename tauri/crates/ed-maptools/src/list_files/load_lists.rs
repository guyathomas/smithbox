//! The tab Load Lists (`LoadListTool`).

use std::sync::Arc;

use sb_contract::list::{ListContent, ListRow, ListSource};
use sb_contract::{AppError, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_project::project_model::{FileKind, ProjectModel};
use sb_project::vfs::VfsPath;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::load_list::{LoadList, LoadListLine};
use super::store::{self, find, is_unsaved, opened};
use super::words;

pub(super) fn register(r: &mut Registry) {
    r.query("map/load-lists/files", |project, (): ()| files(project));
    r.query("map/load-lists/text", |project, args: OfLoadList| {
        Ok(opened::<LoadList>(project, &VfsPath::new(&args.path)?)?.now.plain_text())
    });
    r.edit("map/load-lists/edit", edit);
    r.list("map/load-list", Arc::new(Lines));
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapLoadListFile")]
pub struct LoadListFile {
    pub path: String,
    pub unsaved: bool,
    /// Why it couldn't be read.
    pub error: Option<String>,
}

fn files(project: &Project) -> Result<Vec<LoadListFile>> {
    let model = project.parts.get::<ProjectModel>()?;
    let mut paths: Vec<_> = model.locator.list(FileKind::LoadLists).iter().map(|file| &file.path).collect();
    paths.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    let file = |path: &VfsPath| LoadListFile {
        path: path.to_string(),
        unsaved: is_unsaved::<LoadList>(project, path),
        error: find::<LoadList>(project, path).and_then(Result::err).map(str::to_owned),
    };
    Ok(paths.into_iter().map(file).collect())
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfMapLoadList")]
pub struct OfLoadList {
    pub path: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "EditMapLoadList")]
pub struct EditLoadList {
    pub view: u32,
    pub path: String,
    pub edit: LoadListEdit,
}

/// Lines are counted from 0.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "MapLoadListEdit")]
pub enum LoadListEdit {
    /// An entry that isn't loaded is a comment.
    Enable {
        line: usize,
        enabled: bool,
    },
    Path {
        line: usize,
        text: String,
    },
    Comment {
        line: usize,
        text: String,
    },
    /// Without a place at the end.
    Insert {
        at: Option<usize>,
        what: NewLine,
    },
    Duplicate {
        line: usize,
    },
    Move {
        line: usize,
        down: bool,
    },
    Delete {
        line: usize,
    },
    /// The whole file.
    Text {
        text: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "NewMapLoadListLine")]
pub enum NewLine {
    Entry,
    Comment,
    Blank,
}

fn no_line() -> AppError {
    AppError::not_found("The line is gone")
}

fn edit(project: &mut Project, args: EditLoadList) -> Result<()> {
    let name = words(project, "MAPLST_Edit_Load_List", &[]);
    store::edit(project, args.view, &VfsPath::new(&args.path)?, name, |list: &mut LoadList| {
        use LoadListEdit as Edit;
        let count = list.lines.len();
        match args.edit {
            Edit::Enable { line, enabled } => list.lines.get_mut(line).ok_or_else(no_line)?.set_enabled(enabled),
            Edit::Path { line, text } => list.lines.get_mut(line).ok_or_else(no_line)?.set_path(&text),
            Edit::Comment { line, text } => list.lines.get_mut(line).ok_or_else(no_line)?.set_comment(&text),
            Edit::Insert { at, what } => {
                let line = match what {
                    NewLine::Entry => LoadListLine { path: list.default_path(), ..LoadListLine::default() },
                    NewLine::Comment => LoadListLine { comment: "#".to_owned(), ..LoadListLine::default() },
                    NewLine::Blank => LoadListLine::default(),
                };
                list.lines.insert(at.unwrap_or(count).min(count), line);
            }
            Edit::Duplicate { line } => {
                let copy = LoadListLine::parse(&list.lines.get(line).ok_or_else(no_line)?.text());
                list.lines.insert(line + 1, copy);
            }
            Edit::Move { line, down } => super::move_one(&mut list.lines, line, down),
            Edit::Delete { line } if line < count => {
                list.lines.remove(line);
            }
            Edit::Delete { .. } => return Err(no_line()),
            Edit::Text { text } => list.set_plain_text(&text),
        }
        Ok(())
    })
}

/// `map/load-list`: the lines of a file, with their number in the file as id.
struct Lines;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Args {
    path: Option<String>,
    search: String,
    exact: bool,
    hide_blank: bool,
}

fn list<'a>(project: &'a Project, args: &Args) -> Result<Option<&'a LoadList>> {
    let Some(path) = &args.path else { return Ok(None) };
    let file = find::<LoadList>(project, &VfsPath::new(path)?).and_then(Result::ok);
    Ok(file.map(|file| &*file.now))
}

fn parsed(args: &Json) -> Result<Args> {
    serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))
}

impl ListSource for Lines {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = parsed(args)?;
        let filter = (!args.search.is_empty()).then(|| Filter::parse(&args.search, args.exact));
        let is_shown = |line: &LoadListLine| {
            let is_match = |filter: &Filter| filter.matches(&Candidate::new(&line.text()));
            !(args.hide_blank && line.is_blank()) && filter.as_ref().is_none_or(is_match)
        };
        let lines = list(project, &args)?.map_or(&[][..], |list| &list.lines);
        let rows = (0..).zip(lines).filter(|(_, line)| is_shown(line)).map(|(id, _)| id).collect();
        Ok(ListContent { rows, docs: super::docs::<LoadList>(project, args.path.as_deref())? })
    }

    /// The number, `entry`, `disabled`, `blank` or `comment`, the path and the comment.
    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args = parsed(args)?;
        let lines = list(project, &args)?.map_or(&[][..], |list| &list.lines);
        let row = |id: &u32| {
            let Some(line) = lines.get(*id as usize) else { return ListRow::gone(*id) };
            let kind = match line {
                line if !line.path.is_empty() => "entry",
                line if line.is_blank() => "blank",
                line if line.disabled().is_some() => "disabled",
                _ => "comment",
            };
            let cells = vec![(id + 1).to_string(), kind.to_owned(), line.path.clone(), line.comment.clone()];
            ListRow::new(*id, cells)
        };
        Ok(ids.iter().map(row).collect())
    }
}
