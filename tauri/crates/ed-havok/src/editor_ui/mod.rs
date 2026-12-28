//! The lists of the Havok Editor and the Behavior Editor: the categories, the binders, the files in one, the files of all binders
//! with behaviors, and the objects in a file. Package `havok-editor-ui`.
//!
//! Both editors use the same views. What a view has open is in the [bank](crate::bank::HavokBank), which reads files in tasks; what
//! it has chosen is in [`HavokViews`].

mod behavior_files;
mod binders;
mod changes;
mod files;
mod names;
pub(crate) mod outline;
pub(crate) mod rows;
mod show;
mod views;

use sb_contract::{AppError, Project, Registry, Result};
use sb_core::filter::Filter;
use sb_settings::localization::Argument;
use sb_settings::Localization;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value as Json;

pub use changes::{ChangeHavokFiles, HavokFileEdit};
pub use outline::Outlined;
pub(crate) use outline::{above, row_now, selected_object, Node};
pub(crate) use show::{ask, navigate, reveal, show_file, show_step};
pub use show::{select_loaded, HavokLinkTo, ShowHavok};
pub(crate) use views::emit;
pub use views::{HavokEditorId, HavokView, HavokViews, OfHavokView};

pub fn register(r: &mut Registry) {
    views::register(r);
    show::register(r);
    binders::register(r);
    files::register(r);
    behavior_files::register(r);
    changes::register(r);
    outline::register(r);
}

/// The search of a list, which is among its arguments.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub(crate) struct Search {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub exact: bool,
}

impl Search {
    pub fn filter(&self) -> Filter {
        Filter::parse(&self.text, self.exact)
    }
}

pub(crate) fn args<T: DeserializeOwned>(args: &Json) -> Result<T> {
    T::deserialize(args).map_err(|error| AppError::invalid(format!("Wrong arguments of a list: {error}")))
}

pub(crate) fn flag(is_it: bool) -> String {
    if is_it { "1" } else { "" }.to_owned()
}

pub(crate) fn text(project: &Project, key: &str, arguments: &[&str]) -> String {
    let arguments: Vec<_> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
    project.shared.get::<Localization>().format(key, &arguments)
}
