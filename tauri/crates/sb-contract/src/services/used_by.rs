use serde::Serialize;
use ts_rs::TS;

use crate::{Result, TaskContext};

/// Finds what refers to something. Each editor registers one for its own data; the results are joined. Implemented by
/// the core package of each editor.
pub trait UsedBy: Send + Sync {
    fn uses(&self, cx: &TaskContext, subject: &Subject) -> Result<Vec<Use>>;
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Subject {
    ParamRow {
        param: String,
        id: i32,
    },
    /// By its path in the game.
    File {
        path: String,
    },
    Effect {
        id: i32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Use {
    pub editor: String,
    pub text: String,
    /// The link that goes there.
    pub command: Option<String>,
}
