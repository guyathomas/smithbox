use std::ops::Range;

use ed_param::bank::ParamDoc;
use sb_params::{parse_integer, Param, Value};

/// A row of a param whose fields are read by name. The games name some fields differently, so most reads take several names
/// and use the first that the param has.
#[derive(Debug, Clone, Copy)]
pub struct ParamRow<'a> {
    param: &'a Param,
    index: usize,
}

impl<'a> ParamRow<'a> {
    /// `None` when there is no row at the index.
    pub fn new(param: &'a Param, index: usize) -> Option<Self> {
        (index < param.rows().len()).then_some(Self { param, index })
    }

    /// The first row with an ID.
    pub fn with_id(doc: &'a ParamDoc, id: i32) -> Option<Self> {
        Self::new(doc.param(), doc.rows_with_id(id).next()?)
    }

    pub fn id(self) -> i32 {
        self.param.rows()[self.index].id
    }

    pub fn name(self) -> Option<&'a str> {
        self.param.rows()[self.index].name.as_deref()
    }

    /// The ID and the name, as lists show it.
    pub fn label(self) -> String {
        label(self.id(), self.name())
    }

    /// Whether the param has a field.
    pub fn has(self, field: &str) -> bool {
        self.param.column(field).is_some()
    }

    fn value(self, field: &str) -> Option<Value> {
        self.param.value(self.index, self.param.column(field)?).ok()
    }

    /// `fallback` when the param has none of the fields, or something in it that isn't a number.
    pub fn float(self, fallback: f32, fields: &[&str]) -> f32 {
        let value = fields.iter().find_map(|field| self.value(field));
        value.and_then(|value| value.to_f32().ok()).unwrap_or(fallback)
    }

    /// Like [`float`](Self::float). An unsigned number above `i32::MAX` becomes a negative one, as in C#.
    pub fn int(self, fallback: i32, fields: &[&str]) -> i32 {
        let value = fields.iter().find_map(|field| self.value(field));
        value.and_then(|value| to_int(&value)).unwrap_or(fallback)
    }

    pub fn flag(self, fields: &[&str]) -> bool {
        self.int(0, fields) != 0
    }

    /// The IDs in these fields, each once. 0 and less is none.
    pub(super) fn ids(self, fields: &[&str]) -> Vec<i32> {
        let mut ids = Vec::new();
        for id in fields.iter().map(|field| self.int(0, &[*field])) {
            if id > 0 && !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids
    }
}

/// `(int)Convert.ToInt64(value)`. `None` where that throws.
fn to_int(value: &Value) -> Option<i32> {
    const LONG: Range<f64> = i64::MIN as f64..i64::MAX as f64;
    let rounded = |value: f64| Some(value.round_ties_even()).filter(|value| LONG.contains(value)).map(|v| v as i64);
    let long = match value {
        Value::I8(v) => i64::from(*v),
        Value::U8(v) => i64::from(*v),
        Value::I16(v) => i64::from(*v),
        Value::U16(v) => i64::from(*v),
        Value::I32(v) => i64::from(*v),
        Value::U32(v) => i64::from(*v),
        Value::F32(v) => rounded(f64::from(*v))?,
        Value::F64(v) => rounded(*v)?,
        Value::Text(text) => parse_integer(text).ok()?,
        Value::Bytes(_) => return None,
    };
    Some(long as i32)
}

/// `ProjectileParams.RowLabel`
pub fn label(id: i32, name: Option<&str>) -> String {
    match name {
        Some(name) if !name.is_empty() => format!("{id} {name}"),
        _ => id.to_string(),
    }
}
