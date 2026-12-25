//! What the fields of a param lead to, looked up once for each param.

use std::collections::HashMap;

use ed_param::assets::{FieldMeta, FmgRef, ParamAssets};
use ed_param::bank::ParamDoc;
use sb_params::{Column, DefType, Param, Value};
use sb_project::project_model::AliasType;

/// A field whose value leads to something with a name.
#[derive(Debug, Clone)]
pub(super) struct Link<'a> {
    pub column: Column,
    /// The internal name of the field.
    pub field: &'a str,
    /// The name of the field for people.
    pub label: &'a str,
    pub rows: Vec<RowLink>,
    pub texts: Vec<(&'a FmgRef, Option<Condition>)>,
    pub alias: Option<(AliasType, Option<Condition>)>,
}

/// To the rows of a param, by its index.
#[derive(Debug, Clone, Copy)]
pub(super) struct RowLink {
    pub param: usize,
    pub offset: i32,
    pub condition: Option<Condition>,
}

/// The link only counts when another field of the row has this value.
#[derive(Debug, Clone, Copy)]
pub(super) struct Condition {
    column: Column,
    value: i32,
}

impl Condition {
    /// `None` when the param has no such field, or it is no whole number. Then the link always counts.
    fn new(param: &Param, field: &str, value: i32) -> Option<Self> {
        column(param, field).map(|column| Self { column, value })
    }

    pub fn holds(condition: Option<&Self>, param: &Param, row: usize) -> bool {
        condition
            .is_none_or(|condition| number(param, row, &condition.column).is_none_or(|value| value == condition.value))
    }
}

fn is_whole(column: &Column) -> bool {
    match column.display_type() {
        DefType::S8 | DefType::U8 | DefType::S16 | DefType::U16 | DefType::S32 | DefType::U32 | DefType::B32 => true,
        DefType::Dummy8 => !column.is_byte_array(),
        _ => false,
    }
}

/// The field with an internal name, when it holds whole numbers.
pub(super) fn column(param: &Param, field: &str) -> Option<Column> {
    param.column(field).filter(|column| is_whole(column)).copied()
}

/// The value of a field of a row. Large ones of `u32` are negative, as the links have them.
pub(super) fn number(param: &Param, row: usize, column: &Column) -> Option<i32> {
    Some(match param.value(row, column).ok()? {
        Value::I8(value) => value.into(),
        Value::U8(value) => value.into(),
        Value::I16(value) => value.into(),
        Value::U16(value) => value.into(),
        Value::I32(value) => value,
        Value::U32(value) => value as i32,
        _ => return None,
    })
}

/// The names of fields in the user's language.
#[derive(Clone, Copy)]
pub(super) struct Labels<'a> {
    pub assets: &'a ParamAssets,
    pub language: &'a str,
}

impl<'a> Labels<'a> {
    pub fn of(self, param: &'a Param, column: &Column) -> &'a str {
        let Some(field) = param.field(column) else { return "" };
        let name = param.applied_paramdef().and_then(|def| {
            let annotation = self.assets.annotation(&def.param_type, &field.internal_name, self.language)?;
            Some(annotation.name.trim()).filter(|name| !name.is_empty())
        });
        name.unwrap_or(&field.internal_name)
    }

    /// The fields of a param that lead to something, in their order. `params` has the index of each param by its name.
    pub fn links(self, doc: &'a ParamDoc, params: &HashMap<&str, usize>) -> Vec<Link<'a>> {
        let param = doc.param();
        let Some(meta) = param.applied_paramdef().and_then(|def| self.assets.meta(&def.param_type)) else {
            return Vec::new();
        };
        let link = |column: &Column| {
            let field: &FieldMeta = meta.fields.get(column.field_index())?;
            let condition = |of: &ed_param::assets::RefCondition| Condition::new(param, &of.field, of.value);
            let rows = field.refs.iter().filter_map(|link| {
                let target = *params.get(&*link.param)?;
                Some(RowLink {
                    param: target,
                    offset: link.offset,
                    condition: link.condition.as_ref().and_then(condition),
                })
            });
            let texts = field.fmg_refs.iter().filter(|link| !link.fmg.is_empty());
            let link = Link {
                column: *column,
                field: &param.field(column)?.internal_name,
                label: self.of(param, column),
                rows: rows.collect(),
                texts: texts.map(|link| (link, link.condition.as_ref().and_then(condition))).collect(),
                alias: alias(param, field),
            };
            (!link.rows.is_empty() || !link.texts.is_empty() || link.alias.is_some()).then_some(link)
        };
        param.columns().iter().filter(|column| is_whole(column)).filter_map(link).collect()
    }
}

/// The aliases that name the value of a field.
fn alias(param: &Param, field: &FieldMeta) -> Option<(AliasType, Option<Condition>)> {
    let with_condition = |kind, alias: &ed_param::assets::Alias| {
        let condition = alias.condition.as_ref();
        (kind, condition.and_then(|of| Condition::new(param, &of.field, of.value.trim().parse().ok()?)))
    };
    if field.character_alias {
        Some((AliasType::Characters, None))
    } else if let Some(alias) = &field.flag_alias {
        Some(with_condition(AliasType::EventFlags, alias))
    } else if let Some(alias) = &field.movie_alias {
        Some(with_condition(AliasType::Movies, alias))
    } else if field.cutscene_alias {
        Some((AliasType::Cutscenes, None))
    } else if field.particle_alias {
        Some((AliasType::Particles, None))
    } else if field.sound_alias {
        Some((AliasType::Sounds, None))
    } else {
        None
    }
}
