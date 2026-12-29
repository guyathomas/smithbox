//! The lists of the page: the files with models, the models in one, and what is in the model. Package `visual-model-ui-lists`.
//!
//! - [`choose`]: the file whose models a view lists, and which of them it loads. Links come through here, too.
//! - [`files`]: the lists of files and models.
//! - [`contents`]: the tree of a model, with what is open and hidden in it.

mod choose;
mod contents;
mod files;
mod ref_ids;

use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, Project, Registry, Result};
use sb_core::filter::Filter;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value as Json;

pub use choose::*;
pub(crate) use choose::{go_to, select_objects, Target};
pub use contents::*;
pub(crate) use files::alias_type;
pub use files::*;
pub use ref_ids::RefIds;

use crate::model_core::{ModelBank, ModelDoc, ModelViews};

/// What the lists of a view keep.
#[derive(Debug, Default)]
pub struct Page {
    /// The file whose models are listed. Not always that of the model that is shown.
    file: Option<u32>,
    /// Those of the file, or why they can't be read. `None` until they are read.
    models: Option<std::result::Result<Vec<String>, String>>,
    /// The page has to choose this. Links can't do it themselves, because files are read for it.
    asked: Option<ChooseModel>,
    /// The task reading that choice, from listing its binder until the model is shown.
    choosing: Option<u32>,
    /// What a link selects once the model is there.
    target: Option<choose::Target>,
    /// The row that Contents should scroll to once the link has selected its object.
    pub(crate) jump: Option<ModelJump>,
    /// Rows of the contents that the user opened or closed. The others are as the settings say.
    folds: HashMap<u32, bool>,
    /// The row of the contents that was clicked last. An object can have two.
    clicked: Option<u32>,
    /// Objects that the viewport doesn't show.
    hidden: HashSet<u32>,
    /// The search above the properties.
    pub(crate) properties: Search,
}

impl Page {
    /// An explicit selection takes precedence over an object still waiting for its model.
    pub(crate) fn cancel_target(&mut self) {
        self.target = None;
    }
}

pub fn register(r: &mut Registry) {
    choose::register(r);
    files::register(r);
    contents::register(r);
}

/// The search of a list, which is among its arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub(crate) struct Search {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub exact: bool,
}

impl Search {
    fn filter(&self) -> Filter {
        Filter::parse(&self.text, self.exact)
    }
}

fn args<T: DeserializeOwned>(args: &Json) -> Result<T> {
    T::deserialize(args).map_err(|error| AppError::invalid(format!("Wrong arguments of a list: {error}")))
}

fn shown(project: &Project, view: u32) -> Result<Option<&ModelDoc>> {
    let model = project.parts.get::<ModelViews>()?.get(view)?.model();
    Ok(model.and_then(|model| project.parts.get::<ModelBank>().ok()?.doc(model)))
}

/// Whether the root of the contents is selected, and nothing else.
pub(crate) fn is_root_selected(project: &Project, view: u32) -> Result<bool> {
    Ok(project.parts.get::<ModelViews>()?.get(view)?.root_selected())
}

fn flag(is_it: bool) -> String {
    if is_it { "1" } else { "" }.to_owned()
}
