//! The pages of the Behavior Editor for Armored Core VI: the binders with their `.bhv` files, the lists of what is in a file, the
//! Properties window and the tools. Packages `havok-bhv-ui` and `havok-node-graph`. C#: `Editors/Behavior Editor/GUI` and
//! `Tools`.
//!
//! There is one view. What it shows is in [`BhvSelection`], what is open in its lists in [`BhvViews`].

mod edits;
mod files;
mod graph;
pub mod graph_layout;
mod hex;
mod info;
mod meaning;
mod properties;
mod records;
mod tools;
mod transitions;

pub use meaning::{format_value, FieldsOf, Meaning};
pub use records::{animation_of, tae_animation};

use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, DocId, Event, Part, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_project::vfs::VfsPath;
use sb_settings::Localization;
use serde::Deserialize;
use serde_json::Value as Json;
use ts_rs::TS;

use crate::bhv_backend::{BhvBank, BhvFile, BhvSelection, EDITOR, HISTORY};
use crate::editor_ui::rows::RowIds;

pub fn register(r: &mut Registry) {
    info::register(r);
    files::register(r);
    records::register(r);
    transitions::register(r);
    properties::register(r);
    hex::register(r);
    edits::register(r);
    tools::register(r);
    graph::register(r);
    r.edit("bhv/open", |project, args: OpenBhvRow| {
        let open = &mut project.parts.get_or_default::<BhvViews>().open;
        if args.open {
            open.insert(args.row);
        } else {
            open.remove(&args.row);
        }
        announce(project, ViewChange::Filter);
        Ok(())
    });
}

/// Opens or closes a row of one of the trees.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct OpenBhvRow {
    row: u32,
    open: bool,
}

/// What the lists have open, and the numbers of rows that stand for no object.
#[derive(Debug, Default)]
pub(crate) struct BhvViews {
    open: HashSet<u32>,
    rows: RowIds<Row>,
    tools: tools::Found,
}

impl Part for BhvViews {}

impl BhvViews {
    /// For behaviors that were loaded just now.
    pub fn reset(project: &mut Project) {
        project.parts.insert(Self::default());
    }
}

/// A row that isn't an object of a file.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Row {
    Binder(VfsPath),
    Unreadable(VfsPath, String),
    StructCs(DocId),
    StructDs(DocId),
    Strings(DocId),
    String(DocId, usize),
}

/// The search of a list, which is among its arguments.
#[derive(Debug, Clone, Default, Deserialize)]
struct Search {
    #[serde(default)]
    text: String,
    #[serde(default)]
    exact: bool,
}

impl Search {
    fn of(args: &Json) -> Result<Self> {
        Self::deserialize(args).map_err(|error| AppError::invalid(format!("Wrong arguments of a list: {error}")))
    }

    fn filter(&self) -> Filter {
        Filter::parse(&self.text, self.exact)
    }
}

/// Whether one of the texts of a row matches.
fn matches(filter: &Filter, texts: &[&str]) -> bool {
    texts.iter().any(|text| filter.matches(&Candidate::new(text)))
}

fn words(project: &Project) -> Arc<Localization> {
    project.shared.get::<Localization>()
}

fn selection(project: &Project) -> BhvSelection {
    project.parts.get::<BhvSelection>().copied().unwrap_or_default()
}

/// The file that is shown.
fn shown(project: &Project) -> Result<Option<&BhvFile>> {
    let Some(doc) = selection(project).file() else { return Ok(None) };
    project.parts.get::<BhvBank>()?.file(doc).map(Some)
}

fn announce(project: &mut Project, change: ViewChange) {
    let (editor, view) = (EDITOR.to_owned(), HISTORY.view);
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view, change }));
}

/// An index as the labels take it.
fn number(index: usize) -> i32 {
    i32::try_from(index).unwrap_or(i32::MAX)
}
