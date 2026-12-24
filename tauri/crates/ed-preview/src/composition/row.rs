use ed_param::bank::ParamDoc;
use sb_params::{Param, Value};

/// A row whose fields are found by their names in any case, as those differ between the games: `NpcPlayerSex` and
/// `npcPlayerSex`.
#[derive(Debug, Clone, Copy)]
pub struct FieldRow<'a> {
    param: &'a Param,
    index: usize,
}

impl<'a> FieldRow<'a> {
    /// `None` when there is no row at the index.
    pub fn new(param: &'a Param, index: usize) -> Option<Self> {
        (index < param.rows().len()).then_some(Self { param, index })
    }

    /// The first row with an ID.
    pub fn with_id(doc: &'a ParamDoc, id: i32) -> Option<Self> {
        Self::new(doc.param(), doc.rows_with_id(id).next()?)
    }

    pub fn all(param: &'a Param) -> impl Iterator<Item = Self> + Clone {
        (0..param.rows().len()).map(move |index| Self { param, index })
    }

    pub fn param(self) -> &'a Param {
        self.param
    }

    pub fn id(self) -> i32 {
        self.param.rows()[self.index].id
    }

    pub fn name(self) -> Option<&'a str> {
        self.param.rows()[self.index].name.as_deref()
    }

    pub fn has(self, field: &str) -> bool {
        self.value(field).is_some()
    }

    /// The first field with the name.
    pub fn value(self, field: &str) -> Option<Value> {
        let named = |column: &&_| self.param.field(column).is_some_and(|f| f.internal_name.eq_ignore_ascii_case(field));
        self.param.value(self.index, self.param.columns().iter().find(named)?).ok()
    }

    /// 0 when there is no such field, or no such number in it.
    pub fn int(self, field: &str) -> i32 {
        self.value(field).and_then(|value| value.to_i32().ok()).unwrap_or(0)
    }

    /// 0 when there is no such field, or no number in it.
    pub fn float(self, field: &str) -> f32 {
        self.value(field).and_then(|value| value.to_f32().ok()).unwrap_or(0.0)
    }

    /// The fields that hold numbers, in their order. What is no whole number of 32 bits is left out.
    pub fn ints(self) -> impl Iterator<Item = (&'a str, i32)> {
        self.param.columns().iter().filter_map(move |column| {
            let name = self.param.field(column)?.internal_name.as_str();
            Some((name, self.param.value(self.index, column).ok()?.to_i32().ok()?))
        })
    }
}
