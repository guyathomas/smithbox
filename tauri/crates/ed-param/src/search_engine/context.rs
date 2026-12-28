use std::sync::atomic::AtomicU32;
use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::{AppError, Part, Project, Result};
use sb_params::{Column, DetachedRow, Param, Value};
use sb_settings::localization::Argument;
use sb_settings::{Localization, Settings};

use crate::assets::ParamAssets;
use crate::bank::{ParamBanks, ParamDoc};
use crate::edit_core::{ParamField, ParamViews};
use sb_core::pattern::{Clock, Pattern, PatternError};

/// The variables of mass edit (`newvar`), in the order they were made. Their values are a whole number (`I32`), a number
/// (`F64`) or a text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Variables(pub IndexMap<String, Value>);

impl Part for Variables {}

/// Everything a search looks at. Make a new one for each search, because it also counts the time that patterns take.
pub struct SearchContext<'a> {
    pub(super) project: &'a Project,
    pub(super) allow_modified_filter: bool,
    pub banks: &'a ParamBanks,
    pub assets: &'a ParamAssets,
    pub texts: Arc<Localization>,
    /// Of the names of fields: `ParamEditor_Annotation_Language`.
    pub language: String,
    /// The rows that are selected in the view, in the order they were selected.
    pub selected: Vec<u32>,
    pub variables: Option<&'a Variables>,
    clock: Clock,
    /// How many searches are inside of each other.
    pub(super) depth: AtomicU32,
}

impl<'a> SearchContext<'a> {
    /// `NotFound` when there is no such view.
    pub fn new(project: &'a Project, view: u32) -> Result<Self> {
        Ok(Self {
            project,
            allow_modified_filter: false,
            banks: project.parts.get()?,
            assets: project.parts.get()?,
            texts: project.shared.get(),
            language: project.shared.get::<Settings>().param_editor.ParamEditor_Annotation_Language.clone(),
            selected: project.parts.get::<ParamViews>()?.get(view)?.rows().to_vec(),
            variables: project.parts.get().ok(),
            clock: Clock::default(),
            depth: AtomicU32::new(0),
        })
    }

    /// A row list or mass edit can query the Modified Filter. The filter's own rules
    /// use a fresh ordinary context, so even nested searches cannot re-enter it.
    pub(crate) fn with_modified_filter(project: &'a Project, view: u32) -> Result<Self> {
        Ok(Self { allow_modified_filter: true, ..Self::new(project, view)? })
    }

    pub(super) fn invalid(&self, key: &str, args: &[&dyn Argument]) -> AppError {
        AppError::invalid(self.texts.format(key, args))
    }

    pub(super) fn pattern_error(&self, error: &PatternError) -> AppError {
        let (key, text) = error.text();
        self.invalid(key, &[&text])
    }

    pub(super) fn is_match(&self, pattern: &Pattern, text: &str) -> Result<bool> {
        pattern.is_match(text, &self.clock).map_err(|error| self.pattern_error(&error))
    }

    pub(super) fn unknown_field(&self, field: &str) -> AppError {
        self.invalid("PARAM_SE_Error_Unknown_Field", &[&field])
    }
}

/// A row in one of the params, or a copy of one on the clipboard.
#[derive(Debug, Clone, Copy)]
pub struct RowRef<'a> {
    /// The param it is in, or was copied from.
    pub doc: &'a ParamDoc,
    /// Its index there. `None` for a copy.
    pub index: Option<usize>,
    pub id: i32,
    pub name: Option<&'a str>,
    data: &'a [u8],
    /// Set for a copy.
    pub(crate) copy: Option<&'a DetachedRow>,
}

impl<'a> RowRef<'a> {
    pub fn new(doc: &'a ParamDoc, index: usize) -> Option<Self> {
        let row = doc.param().rows().get(index)?;
        let data = doc.param().row_data(index).ok()?;
        Some(Self { doc, index: Some(index), id: row.id, name: row.name.as_deref(), data, copy: None })
    }

    pub fn copied(doc: &'a ParamDoc, row: &'a DetachedRow) -> Self {
        Self { doc, index: None, id: row.id, name: row.name.as_deref(), data: &row.data, copy: Some(row) }
    }

    pub fn all(doc: &'a ParamDoc) -> Vec<Self> {
        (0..doc.rows().len()).filter_map(|index| Self::new(doc, index)).collect()
    }

    /// `None` for a copy.
    pub fn uid(&self) -> Option<u32> {
        self.index.map(|index| self.doc.row_uid(index))
    }

    pub fn value(&self, field: &ParamField) -> Result<Value> {
        Ok(match field {
            ParamField::Id => Value::I32(self.id),
            ParamField::Name => Value::Text(self.name.unwrap_or_default().to_owned()),
            ParamField::Column(column) => self.column_value(column)?,
        })
    }

    pub(super) fn column_value(&self, column: &Column) -> Result<Value> {
        Ok(column.read(self.data, self.doc.param().big_endian)?)
    }

    /// The row of another bank to compare it with: the same ID, and of several the one in the same place, or else the first.
    pub(crate) fn equivalent<'b>(&self, other: &'b ParamDoc) -> Option<RowRef<'b>> {
        let mut same = other.rows_with_id(self.id);
        let place = match self.index {
            Some(index) if same.len() > 1 => self.doc.occurrence(index),
            _ => 0,
        };
        let index = same.nth(place).or_else(|| other.rows_with_id(self.id).next())?;
        RowRef::new(other, index)
    }
}

/// The first field with a name. `\s` can stand for a space.
pub(super) fn column<'a>(param: &'a Param, field: &str) -> Option<&'a Column> {
    param.column(field).or_else(|| param.column(&field.replace(r"\s", " ")))
}
