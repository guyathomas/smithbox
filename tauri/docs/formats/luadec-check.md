# Check: luadec

What the agent that checked it reported.

## Problems

- **Where:** luadec_core/function_printer.rs, MAX_TEXT **Problem:** The limit of 256 MB on the text was only checked when a block or expression begins. Lines without an expression, such as an empty `return`, went past it, and within thousands of functions each line begins with thousands of spaces. A file of 1.4 MB (3000 functions within each other, 300,000 returns in the last) made the process allocate 19 GB and end. The limit now holds for every piece of text, and that file is an error after 0.7 s and about 330 MB. Test `functions_within_functions`. **Fixed:** true
- **Where:** luadec_core/lua_file.rs, `local_map` **Problem:** Names that begin with a parenthesis are the compiler's own variables and don't count as named locals. The C# asks that with `StartsWith("(")`, which compares by the rules of a language: control characters before the parenthesis are skipped, and a parenthesis before a half-width sound mark (ﾞ or ﾟ) isn't one. Of 3,840 files with odd names, 60 gave a different text. Now all are equal. Real names don't look like that. Fixture `odd_names`. **Fixed:** true
- **Where:** luadec_passes/ssa_transform.rs **Problem:** A Havok Script file has 32 bits for the count of parameters, and the registers are counted from there. A damaged count made this pass allocate 8 to 16 GB. More than 256 registers are now an error before anything is allocated. Lua 5.0 has 8 bits and can't get there. Test `parameters_of_havok_script`. **Fixed:** true
- **Where:** luadec_core/analyzers/local_variables.rs **Problem:** The same count minus 1 overflowed for the lowest number (a panic in debug builds). It wraps around now, as in the C#. Same test. **Fixed:** true
- **Where:** luadec_core/ir/expression.rs `check_tree` **Problem:** Expressions that stand in several places can double in size with each move, which only Havok Script's shared assignments can cause. 64 such moves are 2^64 expressions for everything that walks the tree. `check_tree` now counts each expression as often as it stands there, and fails if there are more than the function has expressions or 100,000, whichever is more. Found by reading. Test `expressions_that_double_are_too_large`. **Fixed:** true
- **Where:** tests/luadec_passes.rs **Problem:** 65 of 170 deliberate changes went unnoticed (see Tests). 31 of them change the result of some file. For each of those there is a case now: 29 small programs in edge_programs.json and the names above. **Fixed:** true
- **Where:** luadec.md, limits **Problem:** The report gave 470 MB, or 990 MB for one file, as the most memory. I found files that need more: 1,240 MB for 600,000 conditions in 4.7 MB, 920 MB for a million jumps in 3.9 MB. That is bounded, and scripts are far from it, so the limits stay as they are. The report is corrected. **Fixed:** true
- **Where:** luadec.md, C# bugs **Problem:** It didn't say how rarely the C# can decompile `while true do … end` and `repeat … until`. Of 373 random scripts with `while true do`, 1 text had such a loop in it, and of 213 with `repeat … until`, 2 had one. The others are functions printed as warnings only, or errors. `is_incomplete` recognizes those two warnings. Same behavior in Rust. Added to the report. **Fixed:** true

## What I confirmed

- The cause of the two differences the first report has: `BitSetArray.CopySetIndicesToSpan` leaves out numbers of a set whose sum wraps around to 0. In my own large programs 2 of 219 differed in the IR of ssa-transform for that reason, with the same text. With only that method corrected in the C#, both are equal.
- Every file for which the C# doesn't end gives one of the three errors about circles. No file for which the C# ends does.
- Reading every C# file in scope beside the Rust gave no other difference in results. Small ones that nothing can show:
  - `AbsorbInstructions` on the block itself empties it in the C# and not in Rust. A block that is its own follow fails before, in ssa-transform, in both.
  - The C# would fail for a list with more keys than values. The counts are always equal.
  - The result's list of functions with warnings (`FunctionsWithWarnings`) isn't ported, and nothing outside reads it.
  - A second loop of passes that isn't within the first would never run, in both. Neither language has one.

## Changes to the core's Api

No signature has changed. Behavior that an agent who starts from commit 15463eae should take over (commit 47e0e02a):

- `FunctionPrinter::print_function` fails with "The decompiled text is too long." for any text over 256 MB.
- `ExpressionRef::check_tree` can fail with "The function is too large.".
- ssa-transform fails with "Register number out of bounds" if `register_count` isn't 0 to 256.
- `Function::locals_at` follows the C# for names with odd characters.
- `LocalVariablesAnalyzer` accepts any `parameter_count`.

## Remaining risks

- No game scripts were available. Everything was compared with random and damaged programs.
- What only Havok Script uses in the core and the passes was read but has never run: assignments after a taken jump, Data instructions, varargs, `is_local_declaration` before the analysis, and the locals of a SETTABLE. My Havok Script files only had Lua 5.0 instructions, and weren't compared with the C#.
- More than half of the equal texts have a function with only warnings. For those the comparison of the IR counts, not the text. 5,724 of the 13,064 texts of my whole programs had no warning.
- The comparisons without IR (25,000 files) are weaker for the same reason.
- A file of a few MB that is made for it can take about 8 s and 1.2 GB. A caller that opens files from strangers should limit their size.
- C# and Rust ran on Linux. On Windows the text of the C# has other line ends, which the comparison ignores.

## Tests

Final state, run by me: `cargo fmt --all --check` is clean, `cargo clippy -p sb-lua --all-targets --locked -- -D warnings` is clean, and `cargo test -p sb-lua --locked` gives 16 passed, 0 failed (6 in luadec_core.rs, 4 in luadec_passes.rs, 6 in luadec_passes_limits.rs). I regenerated the fixtures before and after my changes. Before, all five files came out identical, and afterwards the only one that differs is lua_files.json, by the new case at its end. They take 590 KB of the 600 KB.

Compared with temporary tools that aren't in the repository: my own generator of Lua programs (26 kinds of statements, among them elseif chains, breaks, closures in loops, methods, conditions as values, multiple results), compiled with the application's lua502.dll, and my own mutator, which changes functions in a way that the file stays readable: operands, opcodes, targets of jumps, instructions swapped, moved, copied, removed or without a return, unreachable pieces, jumps into and out of loops. The error message includes the pass and the function.

| Set | Files | Same text | Same error | C# never ends, Rust fails | Different |
|---|---|---|---|---|---|
| Programs, IR after every pass (532,665 dumps equal) | 15,515 | 13,064 | 2,429 | 22 | 0 |
| Large programs, IR after every pass (4,382 dumps equal) | 219 | 32 | 187 | | 0, but the IR of 2 |
| Changed files, IR after every pass (1,493,106 dumps equal) | 69,000 | 31,080 | 37,656 | 264 | 0 |
| Changed files, without IR | 25,000 | 12,976 | 11,900 | 124 | 0 |
| Odd names of local variables | 3,840 | all | | | 0 |

- 17,869 of these files (3,869 programs, 9,000 changed files with IR, 5,000 without) ran with the final code, the others with the first agent's or an earlier state of my fixes.
- Files whose last instruction isn't a return fail early when the C# dumps the IR. That is why some ran without.

Robustness, on a thread with a 1 MB stack:

- 31 files built to be extreme, up to 17 MB: nested functions, loops and expressions, a million jumps, 600,000 conditions, 200 registers over 3000 branches, one closure used thousands of times. No panic or hang. The longest took 7.9 s in an optimized build and 15.8 s in a debug build.
- 301,116 random, cut and damaged files in a debug build (random bytes, counts of up to 4 billion, random instructions): no panic, at most 45 ms and 6 MB.
- 590,793 made-up Havok Script files, 80% of them damaged, through the reader and the core with the passes of Lua 5.0, also in a debug build: no panic, at most 23 ms.

Deliberate changes to the Rust, one at a time in a copy, 170 in all passes, the analyzers, the control flow, the expressions, the printer and the reader:

- 105 made a test fail at once.
- 31 didn't, although some file shows them. They do now.
- 34 still don't. None changes the result of any of 85,475 programs and changed files, and those that could matter for Lua 5.0 none of 3,486 larger ones either. I read the code for each. 4 only matter for Havok Script. The others are checks that repeat an earlier one, values that nothing reads afterwards, or branches that no file reached.
- 5 more changes undo the fixes for the length of the text, the names, the lowest count and the doubling expressions, and a test fails for each. I didn't undo the one for the count of registers, because the test would need up to 16 GB then.
