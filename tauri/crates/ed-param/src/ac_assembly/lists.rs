//! The lists that a design or a part is picked from.

use std::sync::Arc;

use sb_contract::list::ListContent;
use sb_contract::{AppError, ListRow, ListSource, Project, Registry, Result};
use sb_io::encoding::to_lower_invariant;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value as Json;

use super::design::Slot;
use super::designs::{label, Designs};
use crate::bank::{ParamBanks, ParamDoc};

pub fn register(r: &mut Registry) {
    r.list("param/ac-assembly/designs", Arc::new(DesignList));
    r.list("param/ac-assembly/parts", Arc::new(PartList));
}

fn parsed<T: DeserializeOwned>(args: &Json) -> Result<T> {
    T::deserialize(args).map_err(|error| AppError::invalid(format!("The list was opened wrongly: {error}")))
}

/// What was typed, compared with `1200: LOADER 4` without case.
struct Search(String);

impl Search {
    fn new(text: &str) -> Self {
        Self(to_lower_invariant(text))
    }

    fn finds(&self, id: i32, name: &str) -> bool {
        self.0.is_empty() || to_lower_invariant(&label(id, name)).contains(&self.0)
    }
}

/// The arguments of the list `param/ac-assembly/designs`. The id of a row is the ID of the design as `u32`, its cells are the
/// ID and the names.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct DesignArgs {
    search: String,
    /// The row that is chosen.
    current: Option<u32>,
}

struct DesignList;

impl ListSource for DesignList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: DesignArgs = parsed(args)?;
        let designs = project.parts.get::<Designs>()?;
        let search = Search::new(&args.search);
        let found = designs.ids().filter(|id| search.finds(*id, &designs.names(*id)));
        Ok(ListContent { rows: found.map(|id| id as u32).collect(), docs: vec![designs.doc] })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: DesignArgs = parsed(args)?;
        let designs = project.parts.get::<Designs>()?;
        let row = |row: &u32| {
            let id = *row as i32;
            match designs.has(id) {
                true => shown(*row, id, designs.names(id), args.current == Some(*row)),
                false => ListRow::gone(*row),
            }
        };
        Ok(ids.iter().map(row).collect())
    }
}

fn shown(row: u32, id: i32, name: String, is_current: bool) -> ListRow {
    ListRow { selected: is_current, active: is_current, ..ListRow::new(row, vec![id.to_string(), name]) }
}

/// The arguments of the list `param/ac-assembly/parts`: the rows of the param with the parts for a slot. Their cells are the
/// ID and the name.
#[derive(Debug, Clone, Deserialize)]
struct PartArgs {
    slot: usize,
    #[serde(default)]
    search: String,
    /// The row that is in the slot.
    #[serde(default)]
    current: Option<u32>,
}

impl PartArgs {
    fn param<'a>(&self, project: &'a Project) -> Result<&'a ParamDoc> {
        let slot = Slot::known(self.slot).ok_or_else(|| AppError::invalid("Nobody knows what goes into this slot"))?;
        let doc = project.parts.get::<ParamBanks>()?.primary.get(slot.param);
        doc.ok_or_else(|| AppError::not_found(format!("{} isn't loaded", slot.param)))
    }
}

struct PartList;

impl ListSource for PartList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: PartArgs = parsed(args)?;
        let doc = args.param(project)?;
        let search = Search::new(&args.search);
        let rows = doc.param().rows().iter().zip(doc.rows());
        let found = rows.filter(|(row, _)| search.finds(row.id, row.name.as_deref().unwrap_or_default()));
        Ok(ListContent { rows: found.map(|(_, row)| *row).collect(), docs: vec![doc.id] })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: PartArgs = parsed(args)?;
        let doc = args.param(project)?;
        let row = |id: &u32| match doc.index(*id).map(|index| &doc.param().rows()[index]) {
            Some(row) => shown(*id, row.id, row.name.clone().unwrap_or_default(), args.current == Some(*id)),
            None => ListRow::gone(*id),
        };
        Ok(ids.iter().map(row).collect())
    }
}
