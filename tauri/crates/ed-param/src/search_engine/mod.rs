//! The search language for params, rows and fields. Package `param-search-engine` (tauri/docs/wave-1.md).
//!
//! `modified && prop weight ^1$ && !id 100` is three conditions, one after the other. The first word of a condition is the
//! name of a filter, with a `!` to turn it round; what follows are its arguments, the last of which takes the rest of the text.
//! Without a known name the condition is for the default filter. An argument that starts with `$` is a mass edit variable.
//!
//! *Lenient* is for the search bars: patterns ignore case and match anywhere. The other way, for mass edit, they are `^…$`.
//! `pattern.rs` has how they differ from those of .NET.
//!
//! A search that fails is an error, and nothing was found. The search bars of the C# then show everything, with the message
//! (`PARAM_SE_Error_Search_Header`); mass edit goes on as if nothing had matched, and lists the messages at the end.
//!
//! Different from the C#, where the results were clearly not meant:
//! - `!name`, for the default filter, looked for a text with the `!` in it, so it gave everything.
//! - A search inside of a search (`semijoin`, `propwhere`) that failed found nothing, so `!semijoin` with a mistake in it gave
//!   every row. Now the whole search fails.
//! - `propwhere` with a field that isn't there matched nothing, without a word.
//! - `id` made its pattern lower case, so `\D` became `\d`.
//! - `default_value` always failed when strict, and inside of `propwhere` it used the META of another param.
//! - `unique` took every byte array for unique.
//! - Rows that share an ID are compared one by one with those of the other bank, the second with the second, where the C# always
//!   took the first. When the other has fewer, it is the first here too. The rest of the Param Editor compares them like this.
//! - `vars $x` looked for a variable named as the value of `x`.
//! - A field can be written with `\s` for its spaces everywhere, as the message about an unknown field says, not only in `unique`.
//!
//! Not there yet: `fmg` needs the texts (script-text-core), `modifiedfilter` its tool (param-finders-compare). Both fail with
//! `Unsupported`. The default row filter doesn't search the titles from the texts, as the C# does without a Text Editor.

mod context;
mod fields;
mod given;
mod help;
mod language;
mod params;
pub(crate) mod pattern;
mod rows;
mod vars;

use sb_contract::Registry;
use sb_params::Param;

pub use context::{RowRef, SearchContext, Variables};
pub use fields::{FieldSearch, PreparedFields};
pub use given::{GivenRowSearch, GivenRows};
pub use help::{help, CommandHelp, SearchKind};
pub use params::ParamSearch;
pub use rows::RowSearch;
pub use vars::VarSearch;

use crate::edit_core::ParamField;

/// There are no commands: the lists and the fields search with their own, and later mass edit.
pub fn register(_r: &mut Registry) {}

/// `ID` and `Name`, else the first field with that internal name. `\s` can stand for a space.
pub(crate) fn find_field(param: &Param, name: &str) -> Option<ParamField> {
    fields::find(param, name)
}
