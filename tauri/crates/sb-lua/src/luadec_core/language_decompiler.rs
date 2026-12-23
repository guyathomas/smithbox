use super::ir::{FunctionRef, Ir};
use super::{lua_file, PassManager, Result};

/// What belongs to one version of Lua (`ILanguageDecompiler`).
pub trait LanguageDecompiler {
    /// Prepares a function and creates one for each function directly within it (`closures`, in the same order as
    /// `child_functions`). `functions` are all functions of the file.
    fn initialize_function<'a>(
        &self,
        functions: &'a [lua_file::Function],
        function: &'a lua_file::Function,
        ir: &mut Ir<'a>,
        ir_function: FunctionRef,
    ) -> Result<()>;

    /// Translates the bytecode of a function into instructions in its first block.
    fn generate_ir<'a>(
        &self,
        function: &'a lua_file::Function,
        ir: &mut Ir<'a>,
        ir_function: FunctionRef,
    ) -> Result<()>;

    /// Registers the passes that turn those instructions into the source.
    fn add_decompile_passes(&self, pass_manager: &mut PassManager);
}
