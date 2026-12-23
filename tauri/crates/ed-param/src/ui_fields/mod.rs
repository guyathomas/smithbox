//! The fields of a row and their panel. Package `param-ui-fields` (tauri/docs/wave-1.md).

mod fields;
mod rows;
#[cfg(test)]
mod tests;

use sb_contract::Registry;

pub fn register(_r: &mut Registry) {}
