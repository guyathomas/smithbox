//! What an expression of a script is worth in the simulation.

use std::sync::Arc;

use indexmap::IndexMap;
use sb_params::format_f64;

#[derive(Debug, Clone)]
pub(super) enum Value {
    Nil,
    Bool(bool),
    /// With its name if it is a constant's
    Number(f64, Option<Arc<str>>),
    /// A named constant whose value isn't known
    Symbol(Arc<str>),
    /// Something the simulation can't know
    Unknown,
    /// A table the script builds (EZOP_SetAct_*: its operation record)
    Table(Arc<Table>),
    /// The goal's weight table passed by name (an EZOP helper sets its acts' weights)
    WeightTable,
}

impl Value {
    pub fn number(value: f64) -> Self {
        Self::Number(value, None)
    }

    pub fn symbol(name: &str) -> Self {
        Self::Symbol(name.into())
    }

    /// nil and false are false, everything else is true
    pub fn is_truthy(&self) -> bool {
        !matches!(self, Self::Nil | Self::Bool(false))
    }

    pub fn as_number(&self) -> Option<f64> {
        match self {
            Self::Number(value, _) => Some(*value),
            _ => None,
        }
    }

    pub fn as_table(&self) -> Option<&Table> {
        match self {
            Self::Table(table) => Some(table),
            _ => None,
        }
    }

    pub fn is_unknown(&self) -> bool {
        matches!(self, Self::Unknown)
    }

    /// `==` of two known values
    pub fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Nil, Self::Nil) | (Self::WeightTable, Self::WeightTable) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Number(a, _), Self::Number(b, _)) => a == b,
            (Self::Symbol(a), Self::Symbol(b)) => a == b,
            (Self::Table(a), Self::Table(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// The fields of a table in the order they were set, by key: "n:3" for [3], "s:name" for .name
#[derive(Debug, Default)]
pub(super) struct Table {
    pub items: IndexMap<String, Value>,
}

impl Table {
    /// `None` for what isn't a key here
    pub fn key_of(key: &Value) -> Option<String> {
        match key {
            Value::Number(value, _) => Some(format!("n:{}", format_f64(*value))),
            Value::Symbol(name) => Some(Self::key_of_name(name)),
            _ => None,
        }
    }

    pub fn key_of_name(name: &str) -> String {
        format!("s:{name}")
    }

    pub fn get(&self, key: &str) -> Value {
        self.items.get(key).cloned().unwrap_or(Value::Nil)
    }
}

/// `t = {t}` over and over makes a table in a table in a table …, which would overflow the stack when it is dropped one
/// inside the other.
impl Drop for Table {
    fn drop(&mut self) {
        let mut pending: Vec<_> = self.items.drain(..).collect();
        while let Some((_, value)) = pending.pop() {
            if let Value::Table(table) = value {
                if let Some(mut table) = Arc::into_inner(table) {
                    pending.extend(table.items.drain(..));
                }
            }
        }
    }
}
