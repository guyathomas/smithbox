//! The rows that a value refers to (`ParamReferenceResolver.cs`).

use sb_params::Value;
use sb_settings::Localization;

use crate::assets::{FieldReferenceGroup, ParamAssets, ParamMeta, RefCondition};
use crate::bank::{ParamBanks, ParamDoc};
use crate::edit_core::ParamField;
use crate::search_engine::RowRef;

/// A row of the project that a value refers to.
#[derive(Clone)]
pub struct FoundRow<'a> {
    pub row: RowRef<'a>,
    /// Its index in the param.
    pub index: usize,
    /// Its name, and what was added to the value to get to it: `Dagger+100`.
    pub text: String,
}

impl FoundRow<'_> {
    pub fn param(&self) -> &str {
        &self.row.doc.name
    }

    pub fn uid(&self) -> u32 {
        self.row.doc.row_uid(self.index)
    }

    /// The link that goes there.
    pub fn command(&self) -> String {
        format!("param/select/-1/{}/{}", self.param(), self.row.id)
    }

    pub fn new_view(&self) -> String {
        format!("param/select/new/{}/{}", self.param(), self.row.id)
    }
}

/// Where to look for rows.
#[derive(Clone, Copy)]
pub struct Rows<'a> {
    pub banks: &'a ParamBanks,
    pub assets: &'a ParamAssets,
    pub words: &'a Localization,
}

impl<'a> Rows<'a> {
    pub fn meta(&self, doc: &ParamDoc) -> Option<&'a ParamMeta> {
        self.assets.meta(&doc.param().applied_paramdef()?.param_type)
    }

    /// The row of a param that `value` refers to. The IDs of some params are only the start of what refers to them: a value
    /// with the level of a weapon in its last digits leads to the weapon.
    pub fn find(&self, param: &str, offset: i32, value: i32) -> Option<FoundRow<'a>> {
        let doc = self.banks.primary.get(param)?;
        let meta = self.meta(doc);
        let mut id = value.wrapping_add(offset);
        let mut added = signed(offset);
        if id == 0 && meta.is_some_and(|meta| meta.row0_dummy) {
            return None;
        }
        let mut index = doc.rows_with_id(id).next();
        if let (None, 1.., Some(meta)) = (index, id, meta) {
            if meta.fixed_offset != 0 {
                // In place of the offset of the reference, as in C#
                id = value.wrapping_add(meta.fixed_offset);
                added += &signed(meta.fixed_offset);
            }
            if meta.offset_size > 0 {
                id -= id % meta.offset_size;
                added += &format!("+{}", value % meta.offset_size);
            }
            index = doc.rows_with_id(id).next();
        }
        let index = index?;
        let row = RowRef::new(doc, index)?;
        let name = row.name.filter(|name| !name.trim().is_empty());
        let name = name.unwrap_or_else(|| self.words.get("PARAM_References_Unnamed_Row"));
        Some(FoundRow { row, index, text: format!("{name}{added}") })
    }

    /// The rows of a group of params that all count, each with the name of its param in the group.
    pub fn in_group(&self, group: &'a FieldReferenceGroup, value: i32) -> Vec<(&'a str, FoundRow<'a>)> {
        let find = |entry: &'a crate::assets::FieldReference| {
            Some((entry.display_name.as_str(), self.find(&entry.param, 0, value)?))
        };
        group.instances.iter().filter_map(find).collect()
    }
}

/// `+100`, `-1`, or nothing for 0.
fn signed(offset: i32) -> String {
    match offset {
        0 => String::new(),
        offset => format!("{offset:+}"),
    }
}

/// `int.TryParse($"{value}")`: a value that isn't written as a whole number is no ID.
pub fn as_id(value: &Value) -> Option<i32> {
    value.to_string().trim().parse().ok()
}

/// Whether a reference counts in this row. One that asks for a field the param doesn't have always does, as does one whose
/// field isn't a whole number.
pub fn holds(row: &RowRef, condition: Option<&RefCondition>) -> bool {
    let Some(condition) = condition else { return true };
    let value = ParamField::of(row.doc.param(), &condition.field).and_then(|field| row.value(&field).ok());
    value.as_ref().and_then(as_id).is_none_or(|value| value == condition.value)
}
