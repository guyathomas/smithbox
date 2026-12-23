//! What the value of a field leads to: a param row, an effect, a sound, a talk script, an alias or an option of a project
//! enum. Package `core-reference-helpers`; in C# the classes of `Common/Decorators`.
//!
//! A [`Decorator`](sb_contract::Decorator) knows from its metadata what the fields of its editor mean. It gives each row that
//! has a meaning to [`add`] with a [`Link`], and the grid shows where the value leads, goes there and lets the user pick
//! another one. The editor that has the rows, effects, sounds or scripts registers a [`Resolver`] for them, so no editor
//! needs another one. Without a resolver the value is a plain number, or has its alias.
//!
//! ```ignore
//! r.service::<dyn Resolver>(Arc::new(EffectResolver));                       // in ed-fx
//! reference_helpers::add(project, &mut rows[at], &Link::Effect, &value);     // in a decorator of any editor
//! ```

mod decorate;
mod ids;
mod lists;

pub use decorate::{add, decorations};
pub use ids::{convert_to_i64, parse_i32, sound_letter};
pub use lists::{character_files, EnumOption, ProjectEnum, ProjectEnums};

use std::sync::Arc;

use sb_contract::{AppError, Project, Registry, Result, Shared, TaskContext};
use sb_project::project_model::AliasType;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    r.query("references/choices", choices);
    r.task("references/search", |cx, args: SearchOf| search(&cx, &args));
}

/// What the value of a field is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
pub enum Link {
    /// The id of a row in any of these params.
    Param { params: Vec<ParamLink> },
    /// The id of an effect, which may have an alias.
    Effect,
    /// The id of a sound, which may have an alias. `letter` is its type if another field has that ([`sound_letter`]).
    Sound { letter: Option<String> },
    /// The id of a talk script, `t<id>`. The object is in `map`, whose own scripts come first.
    TalkScript { map: Option<String> },
    /// The id of a row in MapGimmickParam, which names a talk script (AC6).
    MapGimmick,
    /// Something that only has an alias, such as an event flag.
    Alias { aliases: AliasType },
    /// An option of a project enum.
    Enum { name: String },
}

/// `ParamRef`, with its condition already looked at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ParamLink {
    pub param: String,
    /// The row has the id of the value and this.
    pub offset: i32,
    /// False when the condition doesn't hold. It is still named, and its rows can be picked.
    pub active: bool,
}

impl Link {
    /// A row of one param, as every editor but the Param Editor has it.
    pub fn param(name: impl Into<String>) -> Self {
        Self::Param { params: vec![ParamLink { param: name.into(), offset: 0, active: true }] }
    }
}

/// Finds what some links lead to. Each editor registers its own with `r.service::<dyn Resolver>(..)`.
#[allow(unused_variables)]
pub trait Resolver: Send + Sync {
    /// What has this id. `None` for a link of another editor, or when the project doesn't have this one, so that nothing is
    /// shown. Called for each field on screen and under the lock of the project, so it doesn't read files: it answers
    /// [`Resolved::Reading`] or [`Resolved::Unread`] instead.
    ///
    /// The id is never one that means "none": it is from 1 on, for [`Link::MapGimmick`] from 0, and any `i32` for
    /// [`Link::Param`]. Only that of a [`Link::Sound`] can be greater than an `i32`.
    fn resolve(&self, project: &Project, link: &Link, id: i64) -> Option<Resolved>;

    /// The rows for a [`Link::Param`] that a search finds. `None` for other links. What it is searched with is as in
    /// [`resolve`](Self::resolve) the resolver's own business.
    fn choices(&self, project: &Project, link: &Link, search: &str) -> Option<Result<Vec<PickChoice>>> {
        None
    }

    /// After [`Resolved::Unread`]: reads everything there is and gives the command that goes to what was found. The outer
    /// `None` is for a link of another editor.
    fn search(&self, cx: &TaskContext, link: &Link, id: i32) -> Option<Result<Option<String>>> {
        None
    }
}

/// Where a value leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved {
    /// In the order to show them. None: nothing has this id.
    Found(Vec<Found>),
    /// What knows it is still being read. The resolver sends `view-changed` or `doc-changed` when it is done.
    Reading,
    /// What knows it couldn't be read.
    Failed,
    /// Nothing that was read so far has this id. [`Resolver::search`] reads the rest.
    Unread,
    /// It leads nowhere, for this reason.
    Broken(String),
}

/// `Found { text, command, ..Found::default() }`
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// The name of the row, the name of the effect's file without extension, the event of the sound, or the script.
    pub text: String,
    /// `param/select/-1/NpcParam/100`
    pub command: String,
    /// `param/select/new/NpcParam/100`, where there are views.
    pub new_view: Option<String>,
    /// Goes to a sound and plays it.
    pub play: Option<String>,
}

/// A value to pick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct PickChoice {
    /// What the edit sends.
    pub value: String,
    pub label: String,
    /// The tooltip. Often empty.
    pub help: String,
}

/// A search while the user types it.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct ChoicesOf {
    pub link: Link,
    pub search: String,
    /// The box beside the search. A search for rows doesn't have it.
    pub exact: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SearchOf {
    pub link: Link,
    pub id: i32,
}

fn resolvers(shared: &Shared) -> Vec<Arc<dyn Resolver>> {
    shared.services::<dyn Resolver>()
}

/// Where the id leads, by the first resolver that knows such links.
pub fn resolve(project: &Project, link: &Link, id: i64) -> Option<Resolved> {
    let ask = |link: &Link| resolvers(&project.shared).iter().find_map(|resolver| resolver.resolve(project, link, id));
    let resolved = ask(link)?;
    if let (Link::Sound { letter: Some(_) }, Resolved::Found(none)) = (link, &resolved) {
        // The type can be wrong, so then every type counts
        if none.is_empty() {
            return ask(&Link::Sound { letter: None });
        }
    }
    Some(resolved)
}

fn choices(project: &Project, args: ChoicesOf) -> Result<Vec<PickChoice>> {
    if let Link::Param { .. } = args.link {
        // As in C#, where the list only comes with the first letter
        if args.search.is_empty() {
            return Ok(Vec::new());
        }
        let ask = |resolver: &Arc<dyn Resolver>| resolver.choices(project, &args.link, &args.search);
        return resolvers(&project.shared).iter().find_map(ask).unwrap_or(Ok(Vec::new()));
    }
    Ok(lists::choices(project, &args))
}

/// The command that goes to what was found, or null.
fn search(cx: &TaskContext, args: &SearchOf) -> Result<Option<String>> {
    let found = resolvers(cx.shared()).iter().find_map(|resolver| resolver.search(cx, &args.link, args.id));
    found.unwrap_or_else(|| Err(AppError::not_found("Nothing can search for this")))
}
