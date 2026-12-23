# Port: luadec

What the agent that wrote it reported.

## Crate

sb-lua (`src/luadec_core`, `src/luadec_passes`)

## Ported

- luadec_core::LuaFile (Utilities/LuaFile.cs): bytecode files of Lua 5.0 and of Havok Script (Lua 5.1), with everything the decompilers and the function browser read: header, functions, constants, locals, upvalue names, line, path and parameter counts.
- luadec_core::ir (IR/*.cs): functions, blocks, instructions, expressions and identifiers. C#'s object graph is one arena (`Ir`) with small references into it (`FunctionRef`, `BlockRef`, `InstructionRef`, `ExpressionRef`).
- luadec_core::cfg and analyzers (CFG/*.cs, Analyzers/*.cs, Utilities/BitSetArray.cs, Interval.cs): blocks, the abstract graph for loops, dominance, definitions and uses, liveness, local variables.
- luadec_core::NetHashSet and NetDictionary: .NET's collections with the order in which .NET enumerates them, because some passes depend on it.
- luadec_core::FunctionPrinter (FunctionPrinter.cs): the source, and the debug form of the IR after each pass.
- luadec_core::PassManager, FunctionContext, decompile_lua_function (PassManager.cs, FunctionContext.cs, LuaDecompiler.cs): passes in order, loops until nothing changes, cached analyses with the same invalidation, exceptions as an error message with the pass and the function.
- luadec_core::LanguageDecompiler (ILanguageDecompiler): what belongs to one Lua version. The rest of the core doesn't know the version.
- luadec_passes::Lua50Decompiler (LanguageDecompilers/Lua50Decompiler.cs): bytecode to IR, and the list of passes.
- luadec_passes, one module per pass: all passes that Lua50Decompiler registers, in the same order and with the same names.
- luadec_passes::decompile and is_incomplete (Editors/Lua Editor/Framework/LuaDecompile.cs): `ToText` for bytecode without readable names, and `IsIncomplete`.

## Not ported

- **Item:** HksDecompiler, CleanupHavokInstructionsPass and MergeMultipleBoolAssignmentPass **Reason:** They are the next package, which starts from here. What they need from the core is there (see Api).
- **Item:** Lua 5.3 (header 0x53, Lua53Decompiler, ResolveClosureUpValues53Pass, printing of the global table) **Reason:** Smithbox only decompiles Lua 5.0 and Havok Script. `LuaFile::read` returns an Unsupported error for 0x53.
- **Item:** Passes that neither Lua50Decompiler nor HksDecompiler registers (AnnotateEnvActFunctions, DetectGenericListInitializers, DetectUnassignedLocals and its old version, DropSsaNaive, EliminateRedundantAssignments, FixBrokenLoops, PeepholeOptimization) **Reason:** Nothing runs them.
- **Item:** Options that Smithbox doesn't set (IncludedFunctionIds, ExcludedFunctionIds, OutputDebugComments, IgnoreDebugInfo, dot graphs, ExtraValidation), Disassemble **Reason:** LuaDecompile.cs only sets CatchPassExceptions, which is always on here. `dump_ir_passes` is all passes or none.
- **Item:** Members nothing calls in these two languages (EliminateDeadAssignments with phiOnly = false, IsListAssignment, NilAssignmentReg, ScopeKilled, UpwardExposed, GetExpressions, Continue, Validate, debug printing other than names) **Reason:** Unused.
- **Item:** The stack trace that C# adds to the message of a failed pass **Reason:** It holds C# method names. The part before it is the same.
- **Item:** The rest of LuaDecompile.cs (Shift-JIS source text, LuaNames, BytecodeGlobals) **Reason:** Another package.

## C# bugs

- **Where:** Printer, functions with a warning **Problem:** Once a function has any warning, only its warnings are printed and its body is left out. LuaDecompile.IsIncomplete knows two of the warnings but not "SSA live range interference detected", so code is missing without the text being marked incomplete. The main function of the fixture `closures` comes out empty that way. **Handled by:** Same text kept, and `is_incomplete` is the same as C#'s. Whoever calls it should also look for the third warning before a decompiled text replaces a script.
- **Where:** Printer, strings **Problem:** Strings are printed without escapes (quotes, backslashes, newlines), and every string key as `.key`, also `Text.two words`, `Text.end` or `Text.1x`. Such text doesn't parse, or means something else. **Handled by:** Same text kept. Fixtures `text` and `constants`.
- **Where:** Printer, numbers **Problem:** Infinite numbers are printed as `Infinity` and `-Infinity`, which Lua reads as global names. **Handled by:** Same text kept, fixture `numbers`.
- **Where:** Values made with and/or **Problem:** `local c = a or b` can become an `if` with a `local` in each branch, under different names, so what is used afterwards is a global. **Handled by:** Same text kept, fixture `values`.
- **Where:** repeat … until with one block or a compound condition **Problem:** build-ast fails with "Index was out of range" or "Unrecognized post-tested loop". **Handled by:** Same error, fixture `too_hard_repeat`.
- **Where:** build-ast, `while true do … end` and `repeat … until` **Problem:** Almost no function with such a loop is decompiled. Mostly it is printed as the warnings "using already code-generated block" and "was not used in code generation", or build-ast fails. Of 373 random scripts with `while true do`, 1 text had such a loop, and of 213 with `repeat … until`, 2 had one. **Handled by:** Same behavior. `is_incomplete` recognizes both warnings.
- **Where:** simplify-if-else-follow-chain, build-ast, merge-compound-conditionals **Problem:** They never end if the follow blocks of conditions form a circle (a `repeat` with a `break` or a condition at its end is enough), if the blocks of the syntax tree do, or if a jump leads back to itself. In Smithbox opening such a script hangs. **Handled by:** Rust notices the circle and returns an error. Fixtures `repeat_until` and `follow_circle`.
- **Where:** Vararg functions that use `arg` **Problem:** expression-propagation-1 fails with "Index was outside the bounds of the array." **Handled by:** Same error.
- **Where:** Values made with and/or in the arguments of a call **Problem:** Some fail with "The given key 'REG…' was not present in the dictionary." **Handled by:** Same error.
- **Where:** All recursive parts **Problem:** No limit on the depth. With a 1 MB stack, as on Windows, the process ended (stack overflow, which can't be caught) for a function with 1000 `if`s in a row, 1000 `elseif`s, 1000 nested `if`s, 1000 nested functions (500 of each worked) or a sum of 5000 values (3000 worked). **Handled by:** Rust runs on a thread with its own stack and has a limit, see below.
- **Where:** BitSetArray.CopySetIndicesToSpan, used for dominance **Problem:** It skips 4 or 8 ints of a set if their sum is 0, but the sum can wrap around to 0 for ints that are not 0. In functions with 97 blocks or more, blocks go missing, and in their place the analysis reads what earlier files left in the array pool. ssa-transform then puts phi functions in the wrong blocks. One of the files below gave a different text alone than after other files, so there is no one text to reproduce. **Handled by:** Rust always uses the right sets, see Deliberate differences.
- **Where:** LuaFile, names of locals **Problem:** `StartsWith("(")` compares by the rules of a language, so control characters before the parenthesis are skipped, and one before a half-width sound mark (ﾞ, ﾟ) isn't found. **Handled by:** Same behavior, fixture `odd_names`.
- **Where:** Lua50Decompiler, boolean constants **Problem:** LuaFile reads them, but the decompiler turns them into nil. The compiler never writes any. **Handled by:** Same text kept.
- **Where:** ValidateJumpDestinationLabelsPass **Problem:** It looks for the conditional jump itself instead of its label, so a missing label isn't reported there but later, by build-cfg. **Handled by:** Same behavior.
- **Where:** Analyzers **Problem:** Uses by phi functions are counted for definitions, the defining block of a phi function is 0 instead of -1, and LocalVariablesAnalyzer skips instructions by changing its loop counter. **Handled by:** Same behavior, with comments, because it decides which locals are declared.

## Deliberate differences

- Functions with 97 blocks or more in which C# loses blocks of a dominance frontier (see C# bugs) are decompiled with the right ones. Of 1000 random functions with 100 to 400 loops and conditions, 8 had such a frontier. In 3 the IR differs from C#, in 2 of them also the text (C# prints one more warning). With only CopySetIndicesToSpan corrected in the C#, all 1000 are equal.
- Where C# doesn't end, Rust returns an error of the pass: "The ends of the conditions go in a circle.", "The blocks of the syntax tree go in a circle." or "A jump leads back to itself."
- Where C# ends the process (stack overflow) or takes practically forever, Rust has limits and returns an error: 10,000 levels of nesting (expressions, blocks, functions, dominator tree), 2 million instructions and 3 million expressions, 2 million nodes in the graph for loops, 256 MB of text (counted for every line), 1 million warnings, 256 registers (Havok Script has 32 bits for the count of parameters), an expression no larger than all expressions of the function or 100,000, counting shared ones each time, and some on the sizes and steps of the analyses. The functions of a large script are far below them.
- One of those limits can matter for text that C# might print if it had the stack and the time: 10,000 lines that all merge into one expression. C# didn't finish them within a minute. Rust returns "The function is nested too deeply."
- The thread has a stack of 256 MB. Memory is only used as far as the stack gets.
- Several analyses and passes work differently to be faster (labels in a map, liveness per register, worklists for phi functions, propagation goes on from the removed definition instead of starting over). The comments there say why the result is the same, and the IR comparisons below cover them.
- An exception from the printer after the last pass goes to the caller in C#. Here it is the `Err` of `decompile_lua_function`.
- `decompile` returns sb_io::Error: Unsupported for bytecode that isn't Lua 5.0, InvalidOperation with C#'s message for a pass that failed.

## Api

```rust
// Reading: a truncated file, a wrong count or an unknown version is an error
luadec_core::LuaFile::read(data: &[u8]) -> sb_io::Result<LuaFile>
LuaFile { header: Header, .. }   version() -> LuaVersion, functions() -> &[Function], main_function() -> &Function
enum LuaVersion { Lua50, Lua51Hks }
Function { function_id, name, path, line_defined, num_up_values, num_params, num_slots, is_var_arg, max_stack_size, up_values_count,
    constants: Vec<Constant>, locals: Vec<Local>, up_value_names, child_functions: Vec<usize>, bytecode: Vec<u8> }

// What the application needs: LuaDecompile.ToText without readable names, and IsIncomplete
luadec_passes::decompile(file: &LuaFile) -> sb_io::Result<String>
luadec_passes::is_incomplete(text: &str) -> bool

// Any language, and the IR after each pass. `source` is Err(message) if a pass failed.
luadec_core::decompile_lua_function(DecompilationOptions { dump_ir_passes }, &dyn LanguageDecompiler, &LuaFile)
    -> luadec_core::Result<DecompilationResult { source: Result<String, String>, ir_results: Vec<PassIrResult { pass, ir }> }>
luadec_passes::Lua50Decompiler   // implements LanguageDecompiler

trait LanguageDecompiler {
    fn initialize_function(&self, functions, function, ir, ir_function) -> Result<()>;   // also creates the functions within it
    fn generate_ir(&self, function, ir, ir_function) -> Result<()>;
    fn add_decompile_passes(&self, pass_manager: &mut PassManager);
}
type Pass = fn(&mut Ir, &mut FunctionContext, FunctionRef) -> Result<bool>;   // true if something changed
```

To add Havok Script:

- Implement `LanguageDecompiler` in a module of its own, with `lua50_decompiler.rs` as the example. Call `ir.check_size()?` for each bytecode instruction.
- `ConditionalJumpLabel::new(ir, destination, condition, post_taken_assignment, killed_locals)` takes the assignment after a taken jump that only HksDecompiler makes.
- The passes are `pub(crate)` in `luadec_passes`. The order is at the end of HksDecompiler.cs and differs from Lua 5.0's: `cleanup-havok-instructions` after apply-labels, `merge-multiple-bool-assignment` after vararg-list-assignment, `expression-propagation-3` after eliminate-dead-phi-2, and no multi-assignment-propagation, validate-liveness-no-interference or remove-fallthrough-jumps.
- `decompile` refuses other versions, as LuaDecompile.cs does. Havok Script needs its own function next to it.
- Small helpers of the C# that Lua 5.0 doesn't need were left out (IsCompare, ImmediateDominator, and similar).

## Changed existing

- crates/sb-lua/src/lib.rs: the two modules.
- crates/sb-lua/Cargo.toml and Cargo.lock: sb-params, by path, because the workspace has no entry for it.

## New dependencies

- sb-params (own crate): `format_f64`, .NET's text of a number.

## Tests

16 tests in tests/luadec_core.rs (6), tests/luadec_passes.rs (4) and tests/luadec_passes_limits.rs (6). The fixtures (590 KB) are written by parity-app/Generators/ScriptLuadecPasses.cs, except programs.json and edge_programs.json, which are its input. The check (luadec-check.md) added three of the tests and edge_programs.json.

- Collections: 40 random series of operations on .NET's HashSet and Dictionary, same order.
- Files: the contents of 7 Lua 5.0 files, one with odd names of locals, and of 6 random Havok Script files made by hand, all cut lengths of a file, wrong counts and versions.
- Programs: 107 (26 written for this, 81 random ones), compiled with the application's lua502.dll. 94 texts and 11 error messages are C#'s, and so is the IR after every pass (3719 dumps, compared by hash, two programs in full). For the other two C# doesn't end.
- Edge cases: 29 small programs, mostly bytecode that the compiler doesn't make. Each depends on a condition in the code that the other tests don't notice. 26 texts, 3 error messages, 899 IR dumps.
- Damaged files: 2000, same text, same error message, or an error in reading or printing like in C#. C# doesn't end for 16 of them, and Rust returns an error.
- Limits: nested functions, expressions and conditions, too much text, any count of parameters, small files of very large instructions, jumps in a circle, all from a thread with a 256 KB stack.

Compared outside the repository, against a console program that runs the C# decompiler. Text and error message have to be equal; for files that can't be read, only that both fail. All of it was run again with the code of commit 15463eae. What the check compared after that is in luadec-check.md. **The only differences are two functions with the frontiers described above.** "Ends only in Rust" are the circles above: C# was stopped after 1 to 20 seconds, and Rust returned one of the three errors for every one of them.

| Set | Files | Same text | Same error | Can't be read | Printer fails | Ends only in Rust |
|---|---|---|---|---|---|---|
| Test scripts of Lua 5.0.2, with the IR after every pass | 20 | 17 | 3 | | | |
| Random programs, with the IR after every pass | 992 | 498 | 486 | | | 8 |
| Random programs, a third of them also without debug information | 18,510 | 12,736 | 5,631 | | | 143 |
| Random control flow | 6,587 | 2,369 | 3,632 | | | 586 |
| Functions with 100 to 400 loops and conditions | 1,000 | 998, 2 different | | | | |
| Large shapes (up to 700 conditions, calls, operands, …) | 171 | 109 | 62 | | | |
| Damaged files | 37,000 | 15,199 | 16,400 | 5,022 | 260 | 119 |

- Many random programs are harder than game scripts: the C# fails for about a third of them, and many of the texts have functions with only warnings, all of those with many loops for example. There only the IR comparisons say something about the code.
- 28,222 IR dumps were equal in the second set, and 6,600 in 200 of the functions with many loops.

Time in release builds, on a shared machine with 4 cores. C# within one process, the best of up to three runs. Rust the first run and the best of three:

| Script | C# | Rust, first | Rust, best |
|---|---|---|---|
| 11,600 lines of functions | 294 ms | 213 ms | 129 ms |
| 9,803 lines with loops | about 21 s | 451 ms | 268 ms |
| 10,004 lines in one function (2000 conditions) | 4.9 s | 148 ms | 88 ms |
| 10,002 lines of a table | 297 ms | 176 ms | 169 ms |
| 6,604 lines of `elseif` (3300) | not done after 60 s | 543 ms | 345 ms |

Those took 24 to 37 MB of memory. Files of up to 8.5 MB built to be as bad as possible (most of them 100,000 instructions of one shape) took at most 2.5 s, and 470 MB of memory, or 990 MB for the 8.5 MB of nested functions. The check found worse ones: 7.9 s for 200 registers over 3000 branches (2.4 MB), and 1,240 MB for 600,000 conditions (4.7 MB).

Not proven here:

- No game scripts were available, so nothing was compared with those. The comment in LuaDecompile.cs says the C# gives back the original bytecode for 637 of Elden Ring's 638 scripts.
- Reading Havok Script was only compared for 6 small files made by hand. What only Havok Script uses in the core and the passes (assignments after a taken jump that several expressions share, ranges of the SELF instruction, Data instructions, its varargs) has never run.
- The bytecode in programs.json and edge_programs.json can't be made again by the generator on Linux, because it needs lua502.dll. The sources are in the files for the 26 own programs and 4 of the edge cases.
- C# was compared on Linux with .NET's invariant culture.
