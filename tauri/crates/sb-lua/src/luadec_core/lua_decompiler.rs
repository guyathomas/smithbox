use super::ir::Ir;
use super::{Exception, LanguageDecompiler, LuaFile, PassIrResult, PassManager, Result};

#[derive(Debug, Clone, Copy, Default)]
pub struct DecompilationOptions {
    /// Keep the IR after each pass (`DumpIrPasses = { "all" }`)
    pub dump_ir_passes: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecompilationResult {
    /// The source, or what went wrong, with the pass and the function
    pub source: std::result::Result<String, String>,
    pub ir_results: Vec<PassIrResult>,
}

/// Enough for [`MAX_DEPTH`](super::MAX_DEPTH) in a debug build. Memory is only used as far as the stack gets.
const STACK_SIZE: usize = 256 << 20;

/// Decompiles all functions of a file, on a thread with a stack that is large enough. (The C# passes the main function.)
/// An `Err` is an exception from the printer after the last pass, which the C# doesn't catch.
pub fn decompile_lua_function(
    options: DecompilationOptions,
    language_decompiler: &(dyn LanguageDecompiler + Sync),
    file: &LuaFile,
) -> Result<DecompilationResult> {
    decompile_single_function(options, language_decompiler, file, 0)
}

/// Decompiles one function of a file, by its id, with the functions within it.
pub fn decompile_single_function(
    options: DecompilationOptions,
    language_decompiler: &(dyn LanguageDecompiler + Sync),
    file: &LuaFile,
    function_id: usize,
) -> Result<DecompilationResult> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn_scoped(scope, || decompile(options, language_decompiler, file, function_id))
            .map_err(|e| Exception::stopped(format!("The decompiler can't be started: {e}")))?
            .join()
            .unwrap_or_else(|_| Err(Exception::stopped("The decompiler failed.")))
    })
}

fn decompile(
    options: DecompilationOptions,
    language_decompiler: &dyn LanguageDecompiler,
    file: &LuaFile,
    main_id: usize,
) -> Result<DecompilationResult> {
    let mut ir = Ir::new();
    let main = ir.add_function(main_id as i32);
    if main_id != 0 {
        // The function around sets this for the ones within it. The C# leaves it at 0 for the main function.
        let function = file.functions().get(main_id).ok_or_else(Exception::list_index)?;
        ir[main].up_value_count = function.up_values_count.max(function.num_up_values.into());
    }
    let mut functions = vec![main; file.functions().len()];
    // Each function comes before the ones within it, which are created with it
    let lua_functions = file.functions_within(main_id);
    let result = file.functions()[lua_functions.clone()].iter().try_for_each(|lua_function| {
        let ir_function = *functions.get(lua_function.function_id).ok_or_else(Exception::list_index)?;
        language_decompiler.initialize_function(file.functions(), lua_function, &mut ir, ir_function)?;
        for (&child, &closure) in lua_function.child_functions.iter().zip(&ir[ir_function].closures) {
            *functions.get_mut(child).ok_or_else(Exception::list_index)? = closure;
        }

        let function = &mut ir[ir_function];
        function.parameter_count = lua_function.num_params as i32;
        function.register_count = lua_function.num_params as i32;
        function.constants = &lua_function.constants;
        language_decompiler.generate_ir(lua_function, &mut ir, ir_function)
    });
    if let Err(e) = result {
        let source = Err(format!("Exception occurred in building IR!\n\n{e}"));
        return Ok(DecompilationResult { source, ir_results: Vec::new() });
    }

    let mut pass_manager = PassManager::new(options);
    language_decompiler.add_decompile_passes(&mut pass_manager);
    pass_manager.run_on_functions(&mut ir, &functions[lua_functions])
}
