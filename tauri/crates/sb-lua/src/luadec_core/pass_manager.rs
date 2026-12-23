use super::analyzers::{DominanceAnalyzer, IdentifierDefinitionUseAnalyzer, LocalVariablesAnalyzer};
use super::ir::{FunctionRef, Ir};
use super::{DecompilationOptions, DecompilationResult, Exception, FunctionPrinter, Result};
use std::rc::Rc;

/// Changes a function. Returns whether it did (as far as the loops of the pass manager are concerned).
pub type Pass = fn(&mut Ir, &mut FunctionContext, FunctionRef) -> Result<bool>;

/// Keeps the analyses of a function between passes, until a pass invalidates them.
#[derive(Debug)]
pub struct FunctionContext {
    function: FunctionRef,
    dominance: Option<Rc<DominanceAnalyzer>>,
    definition_use: Option<Rc<IdentifierDefinitionUseAnalyzer>>,
    local_variables: Option<Rc<LocalVariablesAnalyzer>>,
}

impl FunctionContext {
    fn new(function: FunctionRef) -> Self {
        Self { function, dominance: None, definition_use: None, local_variables: None }
    }

    pub fn dominance(&mut self, ir: &mut Ir) -> Result<Rc<DominanceAnalyzer>> {
        if let Some(analysis) = &self.dominance {
            return Ok(analysis.clone());
        }
        let analysis = Rc::new(DominanceAnalyzer::run(ir, self.function)?);
        self.dominance = Some(analysis.clone());
        Ok(analysis)
    }

    pub fn definition_use(&mut self, ir: &Ir) -> Result<Rc<IdentifierDefinitionUseAnalyzer>> {
        if let Some(analysis) = &self.definition_use {
            return Ok(analysis.clone());
        }
        let analysis = Rc::new(IdentifierDefinitionUseAnalyzer::run(ir, self.function)?);
        self.definition_use = Some(analysis.clone());
        Ok(analysis)
    }

    pub fn local_variables(&mut self, ir: &mut Ir) -> Result<Rc<LocalVariablesAnalyzer>> {
        if let Some(analysis) = &self.local_variables {
            return Ok(analysis.clone());
        }
        let dominance = self.dominance(ir)?;
        let analysis = Rc::new(LocalVariablesAnalyzer::run(ir, self.function, &dominance)?);
        self.local_variables = Some(analysis.clone());
        Ok(analysis)
    }

    pub fn invalidate_dominance(&mut self) {
        self.dominance = None;
    }

    pub fn invalidate_definition_use(&mut self) {
        self.definition_use = None;
    }

    pub fn invalidate_local_variables(&mut self) {
        self.local_variables = None;
    }
}

/// The IR of the main function after a pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassIrResult {
    pub pass: String,
    pub ir: String,
}

/// Runs passes on all functions, each on all of them before the next.
pub struct PassManager {
    options: DecompilationOptions,
    passes: Vec<(&'static str, Pass)>,
    /// The first pass and the end of each loop, in the order they begin
    loops_until_unchanged: Vec<(usize, usize)>,
    open_loops: Vec<usize>,
}

struct LoopState {
    changed: bool,
    iteration_count: u32,
    base_name: String,
}

/// More iterations than this mean that the passes undo each other's changes. The C# goes on forever then.
const MAX_ITERATIONS: u32 = 1_000_000;

impl PassManager {
    pub fn new(options: DecompilationOptions) -> Self {
        Self { options, passes: Vec::new(), loops_until_unchanged: Vec::new(), open_loops: Vec::new() }
    }

    pub fn add_pass(&mut self, name: &'static str, pass: Pass) {
        self.passes.push((name, pass));
    }

    /// Begins a set of passes that run in a loop until none of them changes anything.
    pub fn push_loop_until_unchanged(&mut self) {
        self.open_loops.push(self.loops_until_unchanged.len());
        self.loops_until_unchanged.push((self.passes.len(), usize::MAX));
    }

    pub fn pop_loop_until_unchanged(&mut self) {
        if let Some(index) = self.open_loops.pop() {
            self.loops_until_unchanged[index].1 = self.passes.len();
        }
    }

    pub fn run_on_functions(&self, ir: &mut Ir, functions: &[FunctionRef]) -> Result<DecompilationResult> {
        let mut ir_results = Vec::new();
        let source = match self.run_passes(ir, functions, &mut ir_results)? {
            None => {
                let main = *functions.first().ok_or_else(Exception::list_index)?;
                Ok(FunctionPrinter::print_function(ir, main)?)
            }
            Some(error) => Err(error),
        };
        Ok(DecompilationResult { source, ir_results })
    }

    /// Returns the error message if a pass fails.
    fn run_passes(
        &self,
        ir: &mut Ir,
        functions: &[FunctionRef],
        ir_results: &mut Vec<PassIrResult>,
    ) -> Result<Option<String>> {
        let mut contexts: Vec<_> = functions.iter().map(|&function| FunctionContext::new(function)).collect();
        let mut loop_states: Vec<LoopState> = Vec::new();
        let mut p = 0;
        while p < self.passes.len() {
            // Enter a loop
            if self.loops_until_unchanged.get(loop_states.len()).is_some_and(|&(begin, _)| begin == p) {
                let base_name = match loop_states.last() {
                    Some(state) => format!("{}_{}", state.base_name, state.iteration_count),
                    None => String::new(),
                };
                loop_states.push(LoopState { changed: false, iteration_count: 0, base_name });
                continue;
            }

            // Leave or restart a loop
            let depth = loop_states.len();
            if let Some(state) = loop_states.last_mut() {
                let (begin, end) = self.loops_until_unchanged[depth - 1];
                if end == p {
                    if std::mem::take(&mut state.changed) {
                        state.iteration_count += 1;
                        if state.iteration_count > MAX_ITERATIONS {
                            return Err(Exception::stopped("The passes don't come to an end."));
                        }
                        p = begin;
                    } else {
                        loop_states.pop();
                    }
                    continue;
                }
            }

            let (name, pass) = self.passes[p];
            let pass_name = match loop_states.last() {
                Some(state) => format!("{name}{}_{}", state.base_name, state.iteration_count),
                None => name.to_string(),
            };
            let mut changed = false;
            for (i, (context, &function)) in contexts.iter_mut().zip(functions).enumerate() {
                match pass(ir, context, function) {
                    Ok(function_changed) => changed |= function_changed,
                    Err(e) => {
                        let error = format!("Exception occurred!\nPass: {pass_name}\nFunction ID: {i}\n\n{e}");
                        return Ok(Some(error));
                    }
                }
            }
            if let Some(state) = loop_states.last_mut() {
                state.changed |= changed;
            }

            if let (true, Some(&main)) = (self.options.dump_ir_passes, functions.first()) {
                match FunctionPrinter::print_function(ir, main) {
                    Ok(ir) => ir_results.push(PassIrResult { pass: pass_name, ir }),
                    Err(e) => {
                        let error = format!("Exception occurred printing IR!\nPass: {pass_name}\n\n{e}");
                        ir_results.push(PassIrResult { pass: pass_name, ir: String::new() });
                        return Ok(Some(error));
                    }
                }
            }
            p += 1;
        }
        Ok(None)
    }
}
