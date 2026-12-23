//! The tools that are always offered: the project as a whole, its log, its files, and what each editor has a part in.

mod checks;
mod container;
mod data;
mod files;
mod logs;
mod status;
pub(super) mod vanilla;

use super::catalog::ToolSource;
use super::tool::Tool;

pub(super) struct CoreTools;

impl ToolSource for CoreTools {
    fn group(&self) -> Option<&'static str> {
        None
    }

    fn tools(&self) -> Vec<Tool> {
        let mut tools = status::tools();
        tools.extend([logs::tool(), checks::tool()]);
        tools.extend(vanilla::tools());
        tools.extend(files::tools());
        tools
    }
}
