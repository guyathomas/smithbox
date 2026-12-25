use ed_param::bank::{ParamBanks, ParamDoc};
use sb_contract::Project;
use sb_params::param::{Column, Param};

/// A param with some of its fields, which are found by their internal names without regard to case
/// (`CharacterComposition`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Table<'a, const N: usize> {
    param: &'a Param,
    columns: [&'a Column; N],
}

impl<'a, const N: usize> Table<'a, N> {
    /// `None` when the param has no rows, or lacks one of the fields.
    pub fn new(param: &'a Param, fields: [&str; N]) -> Option<Self> {
        let find = |name: &str| {
            let is_it = |column: &&Column| {
                param.field(column).is_some_and(|field| field.internal_name.eq_ignore_ascii_case(name))
            };
            param.columns().iter().find(is_it)
        };
        let columns: Vec<_> = fields.into_iter().filter_map(find).collect();
        let columns = columns.try_into().ok()?;
        (!param.rows().is_empty()).then_some(Self { param, columns })
    }

    /// Where one of the fields is.
    pub fn column(&self, at: usize) -> &'a Column {
        self.columns[at]
    }

    /// The same for a param of the project.
    pub fn of(project: &'a Project, name: &str, fields: [&str; N]) -> Option<Self> {
        Self::new(doc(project, name)?.param(), fields)
    }

    /// The whole numbers in a row. 0 for anything else.
    pub fn numbers(&self, row: usize) -> [i32; N] {
        self.columns.map(|column| self.param.value(row, column).and_then(|value| value.to_i32()).unwrap_or_default())
    }

    /// The numbers in a row. 0 for anything else.
    pub fn floats(&self, row: usize) -> [f32; N] {
        self.columns.map(|column| self.param.value(row, column).and_then(|value| value.to_f32()).unwrap_or_default())
    }

    /// The numbers of the rows with their ids, in their order.
    pub fn rows(&self) -> impl Iterator<Item = (i32, [i32; N])> + '_ {
        self.param.rows().iter().enumerate().map(|(index, row)| (row.id, self.numbers(index)))
    }

    /// The first row with an id.
    pub fn find(&self, id: i32) -> Option<usize> {
        self.param.index_of_id(id)
    }
}

pub(crate) fn doc<'a>(project: &'a Project, name: &str) -> Option<&'a ParamDoc> {
    project.parts.get::<ParamBanks>().ok()?.primary.get(name)
}
