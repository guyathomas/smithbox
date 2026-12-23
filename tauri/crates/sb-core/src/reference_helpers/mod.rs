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
use sb_settings::settings::Localization;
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
    /// The id of a row in MapGimmickParam, which names a talk script (AC6). Only the resolver knows which script that is, so
    /// it says with [`Resolved::Broken`] that this one isn't there.
    MapGimmick,
    /// Something that only has an alias, such as an event flag. For [`AliasType::Animations`] there is [`Link::Animation`].
    Alias { aliases: AliasType },
    /// An animation of a character such as `c2041`, or of all of them. `is_short`: 3000 is `a00_3000`, as in the older games,
    /// and not `a000_003000`.
    Animation { character: Option<String>, is_short: bool },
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
    /// What has this id. `None` for a link of another editor, or when the project has nothing of this kind: the editor is off,
    /// or the game has none of these params. Then nothing is shown but an alias. Called for each field on screen and under
    /// the lock of the project, so it doesn't read files: it answers [`Resolved::Reading`] or [`Resolved::Unread`] instead.
    ///
    /// The id is never one that means "none": it is from 1 on, for [`Link::MapGimmick`] from 0, and any `i32` for
    /// [`Link::Param`]. Only that of a [`Link::Sound`] can be greater than an `i32`.
    fn resolve(&self, project: &Project, link: &Link, id: i64) -> Option<Resolved>;

    /// The first rows for a [`Link::Param`] that a search finds, 15 as in C#. `None` for other links.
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
    /// What knows it is still being read. The resolver sends `doc-changed` when it is done, without a document if it has none:
    /// a grid with links asks again after each one of its project.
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

/// The values to pick from, as far as they were asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
pub struct Choices {
    pub choices: Vec<PickChoice>,
    /// Of all that the search finds.
    pub count: u32,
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
    /// The first one that is wanted, and how many.
    pub first: u32,
    pub count: u32,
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

fn choices(project: &Project, args: ChoicesOf) -> Result<Choices> {
    let all = match args.link {
        // As in C#, where the list only comes with the first letter
        Link::Param { .. } if args.search.is_empty() => Vec::new(),
        Link::Param { .. } => {
            let ask = |resolver: &Arc<dyn Resolver>| resolver.choices(project, &args.link, &args.search);
            resolvers(&project.shared).iter().find_map(ask).unwrap_or(Ok(Vec::new()))?
        }
        _ => lists::choices(project, &args),
    };
    let count = all.len() as u32;
    let choices = all.into_iter().skip(args.first as usize).take(args.count as usize).collect();
    Ok(Choices { choices, count })
}

/// The command that goes to what was found, or null.
fn search(cx: &TaskContext, args: &SearchOf) -> Result<Option<String>> {
    // The only link that has one
    cx.title(cx.shared().get::<Localization>().get("ESD_Reference_Search_All"));
    let found = resolvers(cx.shared()).iter().find_map(|resolver| resolver.search(cx, &args.link, args.id));
    found.unwrap_or_else(|| Err(AppError::not_found("Nothing can search for this")))
}
