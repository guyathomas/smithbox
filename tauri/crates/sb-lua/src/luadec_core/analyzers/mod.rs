//! What the passes find out about a function. [`FunctionContext`](super::FunctionContext) keeps the results between
//! passes.

mod dominance;
mod identifier_definition_use;
mod local_variables;

pub use dominance::DominanceAnalyzer;
pub use identifier_definition_use::IdentifierDefinitionUseAnalyzer;
pub use local_variables::LocalVariablesAnalyzer;
