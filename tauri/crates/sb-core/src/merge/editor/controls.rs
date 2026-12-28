//! Optional controls and previews for the file currently being reviewed. A query for one file keeps
//! derived previews and destination lists out of the per-view summary.
use sb_contract::{AppError, Project, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{current, is_outdated, mutable, Driver};
use crate::merge::MergeNotice;

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MergeFileRequest")]
pub(super) struct Request {
    view: u32,
    run: u32,
    group: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ChangeMergeFile")]
pub(super) struct Update {
    #[serde(flatten)]
    file: Request,
    key: String,
    value: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "MergeFileControl")]
pub struct Control {
    pub key: String,
    pub label: String,
    pub value: String,
    /// Stored value and displayed text.
    pub options: Vec<(String, String)>,
}

#[derive(Debug, Default, Clone, Serialize, TS)]
#[ts(rename = "MergeFileDetails")]
pub struct Details {
    pub controls: Vec<Control>,
    pub notices: Vec<MergeNotice>,
    /// Read-only differences inside an item that must be decided as a whole.
    pub comparisons: Vec<(String, [Option<String>; 3])>,
}

pub(super) fn details<D: Driver>(project: &Project, args: Request) -> Result<Details> {
    let group = current::<D>(project, args.view, args.run)
        .and_then(|plan| plan.group(args.group))
        .ok_or_else(|| is_outdated(project))?;
    D::details(project, group)
}

pub(super) fn update<D: Driver>(project: &mut Project, args: Update) -> Result<()> {
    let plan = mutable::<D>(project, args.file.view, args.file.run)?;
    let group = plan
        .groups
        .iter_mut()
        .find(|group| group.id == args.file.group)
        .ok_or_else(|| AppError::not_found("The merge file is no longer available"))?;
    D::set_option(group, &args.key, &args.value)
}
