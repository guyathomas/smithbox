# Port: lua-lang

What the agent that wrote it reported, corrected where the check (`lua-lang-check.md`) found it wrong. Package script-lua-lang: the
Lua lexer, syntax check, readable names, and the script tools behind the Lua and Havok editors.

## Crate

sb-lua, module `lua_lang`

## Ported

From `src/Smithbox.Program/Editors/Lua Editor/Framework/`:

- LuaLexer.cs: `lexer.rs` (tokens), `shift_jis.rs` (ShiftJis, FindUnencodable), `chars.rs` (what .NET calls a letter, digit or space)
- LuaSyntax.cs: `syntax.rs`, with SourceOf in `parser.rs`
- LuaParser.cs: `parser.rs`, and the problems in `problem.rs`
- LuaNames.cs: `names.rs`
- LuaScriptStructure.cs: `structure.rs`
- LuaReferences.cs: `references.rs`, with LuaAct.MinAnimationId, and .NET's `List.Sort` in `sort.rs`
- LuaCompile.cs and LuaDecompile.cs, but for the calls into the compiler and decompiler: `compile.rs`, `decompile.rs`
- `source.rs` is new: a script's text with positions in UTF-16 units

## Not ported

- **Item:** LuaCompile.ToBytecode and CanReopen, LuaDecompile.ToText and BytecodeGlobals **Reason:** They call the compiler and the decompiler, which are ported separately. Everything around those calls is here; see "Left to wire up".
- **Item:** LuaCompile.IsAvailable **Reason:** The compiler is always there now.
- **Item:** The other files of the Lua Editor (LuaBattleGoal, LuaSituation, LuaScriptCommands and so on) **Reason:** Later packages.

## Left to wire up

When `lua50_compiler`, `luadec_core` and `luadec_passes` are in the crate. The names of the decompiler's items are those in its
branch on 2026-12-23.

In `compile.rs`. Tried in a scratch program with a copy of the compiler's unfinished branch: Japanese strings came through, and
the error for `y = = 2` started with `bad.lua:2:`.

```rust
#[derive(Debug, thiserror::Error)]
pub enum LuaCompileError {
    #[error(transparent)]
    Unencodable(#[from] LuaUnencodable),
    /// Lua's own message
    #[error("{0}")]
    Lua(String),
}

pub fn to_bytecode(text: &str, entry_name: &str) -> Result<Vec<u8>, LuaCompileError> {
    let chunk_name = encode(&format!("@{entry_name}"))?;
    lua50_compiler::compile(&compiler_source(text)?, &chunk_name)
        .map_err(|e| LuaCompileError::Lua(shift_jis::decode(&e.message)))
}

pub fn can_reopen(bytecode: &[u8]) -> bool {
    decompile::to_text(bytecode, false).is_ok_and(|text| is_complete(&text))
}
```

In `decompile.rs`. Not compiled or run:

```rust
#[derive(Debug, thiserror::Error)]
pub enum LuaDecompileError {
    #[error(transparent)]
    Read(#[from] sb_io::Error), // or luadec_core's own error
    /// LUA_Data_Not_Lua50
    #[error("Not Lua 5.0 bytecode ({0:?}).")]
    NotLua50(LuaVersion),
    /// What the decompiler says (LUA_Data_Decompile_Failed if it says nothing)
    #[error("{0}")]
    Decompiler(String),
}

pub fn to_text(data: &[u8], readable_names: bool) -> Result<String, LuaDecompileError> {
    if !is_bytecode(data) {
        return Ok(shift_jis::decode(data));
    }
    let lua = LuaFile::read(data)?;
    if lua.version() != LuaVersion::Lua50 {
        return Err(LuaDecompileError::NotLua50(lua.version()));
    }
    let result = decompile_lua_function(DecompilationOptions::default(), &Lua50Decompiler, &lua)?;
    let text = result.source.map_err(LuaDecompileError::Decompiler)?;
    Ok(decompiled_text(&text, readable_names))
}

pub fn bytecode_globals(data: &[u8]) -> Result<Vec<String>, LuaDecompileError> {
    let lua = LuaFile::read(data)?;
    let mut names: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    let mut pending = vec![lua.main_function().function_id];
    while let Some(function) = pending.pop().and_then(|id| lua.functions().get(id)) {
        let constant = |i: usize| match function.constants.get(i)? {
            Constant::String(text) => text.as_deref(),
            _ => None,
        };
        names.extend(set_globals(&function.bytecode, constant).filter(|&name| seen.insert(name)).map(String::from));
        pending.extend(function.child_functions.iter().rev());
    }
    Ok(names)
}
```

Then port `LuaCompileTests.cs`, and check that `bytecode_globals(to_bytecode(text))` is `parse(text).globals`, which is what the
.luagnl depends on.

## C# bugs

- **Where:** LuaLexer.Tokenize **Problem:** A text that ends with a backslash inside a quoted string throws ArgumentOutOfRangeException, so typing `x = "abc\` at the end of a script throws in the syntax check. **Handled by:** Rust reports an unfinished string.
- **Where:** LuaLexer.Tokenize, long strings, long comments and strings continued with a backslash that never close **Problem:** The line is the last one, but the column is counted from where the text started, so it is zero or negative ("Line 3, column -8"), and the editor's marker is in the wrong place. **Handled by:** Same position kept, so `LuaProblem::column` is signed. A better one is the token's own line and column.
- **Where:** LuaParser, everything recursive **Problem:** There is no limit to nesting, and the process ends with a stack overflow. With the 1.5 MB of a Windows thread that takes between 800 and 900 parentheses (500 to 1000 for tables, calls, functions, `if` and `do`; 3000 to 5000 for `not` and `..`), measured on Linux with a thread of that size. **Handled by:** See below.
- **Where:** LuaParser, `t[1] = function … end` and `f().x = function … end` in the main chunk **Problem:** Gives a definition whose name is null. LuaScriptStructure.DefinedFunctions then throws NullReferenceException, and from reading the code so do LuaDefinitionIndex.Find and its index of aicommon, which catches it and drops the rest of the index. **Handled by:** `LuaDefinition::name` is an Option, and `defined_functions` leaves these out. Later packages must do the same.
- **Where:** LuaLexer.ShiftJis, reading **Problem:** 398 byte pairs that code page 932 defines read as '?', because .NET only accepts pairs it would also write. These are the second places of characters that have two, such as ≒ at 87 90 and the NEC copies of the IBM kanji from ED 40. A source script with one loses the character, and saving writes the '?'. **Handled by:** Same result kept.
- **Where:** LuaNames **Problem:** A name can come out that isn't one, and the script then no longer parses: `goal:GetParam(1.5)` gives `param1.5`, a function named `_1` gives `1`. **Handled by:** Same output kept.
- **Where:** LuaNames.BattleActivateNames **Problem:** `Common_Battle_Activate(ai, goal, a, b, c, 1)` is taken as a call with five names, as the token after the last comma isn't checked. Harmless. **Handled by:** Same output kept.
- **Where:** LuaSyntax, loops **Problem:** The conditions of while and repeat and the ranges of for aren't in the tree, so LuaReferences misses an ID used there. **Handled by:** Same result kept.
- **Where:** LuaScriptStructure.IsIdentifier **Problem:** Accepts a name with a line break at its end (`$`), and `end` with one. The callers trim, so it doesn't show. **Handled by:** Same result kept.

## Deliberate differences

- More than 10,000 statements and values inside each other give a problem, `LuaMessage::TooDeep`. Below that the result is the C#'s where it has one. Lua's own compiler refuses more than 200. The parser recurses at most 50 levels on the caller's stack, and parses deeper scripts again on a thread with 80 MB of stack reserved. **Its text needs a new localization key, `LUA_Syntax_Too_Deep`.**
- A character outside the basic plane is two tokens and two problems in the lexer, as in the C#, but each names the whole character where the C# names half of one.
- A string that ends the text with a backslash, and definitions without a name: see the bugs above.
- `text.StartsWith("Get")` and `"GOAL_"` use the culture in the C#. For characters Shift-JIS has, that only matters before a halfwidth voicing mark (ﾞ or ﾟ), which is followed. For 27 letters of other scripts (Arabic and others, found by trying every one) it isn't; such a script can't be saved.
- `name.EndsWith("_arg0")`, `"_arg1"` and `"_arg2"` in LuaNames use the culture as well, so the C# also takes 105 digits of other scripts as 0, 1 or 2 there (`f1_arg٠`). Not followed: Shift-JIS has none of them.
- `battle_template` and `logic_template` put in the name as it is, where the C# also changes a Windows line end inside the name to `\n`. The callers only pass identifiers.
- `escape_trail_bytes` leaves alone characters Shift-JIS doesn't have, where the C# throws. `compiler_source` returns the error, with its place.
- The tree is lists of nodes that refer to each other by id, instead of objects: `a + b + c …` with 100,000 parts is a tree as deep, and neither walking, copying nor dropping it recurses. Walks (`all_statements`, `calls`) are iterators with their own stack.
- Work that grew with the square of the script's size doesn't: looking up locals in nested scopes, the names of `a.b.c…` chains, numbering equal names, and finding the parenthesis before an argument.
- `insert_lines` and `remove_lines` take unsigned line numbers.

## Api

Positions, lengths and columns are in UTF-16 units; lines and columns are 1-based; token indexes are places in `tokens`.

```rust
// sb_lua::lua_lang
LuaSource::new(text)  .as_str() .len() .is_empty() .slice(start, length) -> &str .text(&token) -> &str
tokenize(&LuaSource, Option<&mut Vec<LuaProblem>>, keep_comments: bool) -> Vec<LuaToken>
LuaToken { kind: LuaTokenKind, word: &'static str, start, length, line, column }  .is("(") .end()   // Copy
enum LuaTokenKind { Name, Keyword, Number, String, Comment, Symbol, EndOfFile, Error }
KEYWORDS: [&str; 21]

parse(text) -> LuaParseResult
LuaParseResult { source: LuaSource, problems: Vec<LuaProblem>, tokens, tree: Option<LuaTree>, globals: Vec<String>,
                 definitions: Vec<LuaDefinition>, top_level_statements: Vec<(usize, usize)>, top_level_locals: HashSet<String> }
  .is_valid() .text(&token) -> &str .source_of(&node) -> &str .line_of(&node) -> usize
LuaDefinition { name: Option<String>, line, column, is_function, is_top_level }

LuaProblem { line: usize, column: isize, message: LuaMessage }
LuaMessage (an enum, English text with Display)  .key() -> &'static str  .arguments() -> Vec<LuaArgument>
enum LuaArgument { Text(String), Key(&'static str) }   // Key: localize it first ("end of file")

LuaTree  tree[id] for BlockId, StatId, ExprId (Copy, Eq, Hash)
  .main() -> BlockId  .top_level(), .stats_of(block) -> iterator of &LuaStat
  .all_statements(block) -> iterator of StatId  .child_blocks(stat)  .calls(stat), .calls_in(expr) -> iterator of ExprId
  .as_number(expr) -> Option<f64>  .name(expr) -> Option<&str>  .call(expr) -> Option<&LuaCall>  .function(expr) -> Option<&LuaFunction>
  .global_functions() -> iterator of (&str, ExprId)   // AddGlobalFunctions keeps the first of a name
LuaBlock { first, last, stats }  LuaStat { first, last, kind: LuaStatKind }  LuaExpr { first, last, kind: LuaExprKind }
enum LuaStatKind { If { clauses: Vec<LuaClause>, else_body }, Assign { targets, values }, Local { names, values }, Call { call },
                   Function { name, is_local, function }, Return { values }, Loop { keyword, body }, Break }
enum LuaExprKind { Number(f64), String, Constant(&'static str), Name(String), Field { object, name }, Index { object, key },
                   Call(LuaCall), Function(LuaFunction), Binary { operator, left, right }, Unary { operator, operand },
                   Paren(ExprId), Table(Vec<LuaTableField>) }

LuaReferences::read(&parse) { sp_effects, animations: Vec<LuaReference { id: i64, uses: Vec<LuaReferenceUse { call, line }> }> }
MIN_ANIMATION_ID

chars::{is_letter, is_digit, is_letter_or_digit, is_white_space, is_upper, is_lower}(char) -> bool   // as .NET's
names::apply(text) -> String
shift_jis::{decode(bytes) -> String, encode(text) -> Result<Vec<u8>, LuaUnencodable>, find_unencodable(text) -> Option<LuaUnencodable>}
LuaUnencodable { line, column, character }  LuaUnencodable::KEY
compile::{compiler_source(text) -> Result<Vec<u8>, LuaUnencodable>, escape_trail_bytes(text), is_complete(decompiled)}
decompile::{is_bytecode(data), is_incomplete(text), decompiled_text(text, readable_names), set_globals(bytecode, string_constant)}
structure::{registrations, list_constants, defined_functions, owns_goal, rename_id, contains_id, rename_ids, copy_constant_name,
            copy_registration_name, rename_script, insert_lines, remove_lines, is_identifier, battle_template, logic_template,
            GOAL_LIST_PREFIX, LOGIC_LIST_PREFIX, LuaRegistration, LuaListConstant}
```

For the packages on top of this:

- An id is only good for its tree. What the C# keeps as a reference to a node of another script (the functions of aicommon in
  LuaSituation) has to be the script's parse result and an id.
- Code that looks at the characters of a script (LuaSituation.LooksLikeConstant, LuaHoverDocs.Receiver, the completion) has to ask
  `chars`, not Rust's `char`, to give the C#'s answers.
- `LuaParseResult` and `LuaReferences` can be used from several threads, so a parse can be shared in an `Arc`.
- A number's text is `sb_params`' `format_f64`.
- In LuaSituation, the `IsCooldown` case of Eval looks up `Text(c.Arguments[2])` without asking `run.Foreign`, as the cases around it
  do. For a function of aicommon that reads the place from the wrong script. (From reading the code.)
- The compiler's message must be read with `shift_jis::decode`, as the C# does, not with `sb_io`'s decoder: they differ
  when the message was cut in the middle of a character.
- None of the types implement serde's traits yet. The page gets what `ed-lua` makes of them.

## Changed existing

- sb-lua: `lib.rs` (the module) and `Cargo.toml`.

## New dependencies

None new to the workspace. sb-lua now uses sb-scripts (for LuaInfo's Goal, in `owns_goal`) and thiserror.

## Tests

`cargo test -p sb-lua --locked`: 12 passed, 7 in `tests/lua_lang.rs`, 4 in `tests/lua_lang_hostile.rs` and 1 in `sort.rs`. `cargo clippy -p sb-lua
--all-targets --locked -- -D warnings` and `cargo fmt --all --check` are clean.

Fixtures (348 KB, from `parity-app/Generators/ScriptLuaLang.cs`; a second run gave the same bytes):

- 226 scripts, with everything the C# says about each as text: tokens with comments, problems with position, key and English text,
  tree, globals, definitions, statement ranges, calls and their source text, registrations, list constants, functions, references,
  readable names, a renamed copy, edited lines, and the Shift-JIS bytes. 24 are written in the style of the games' scripts or for
  one purpose, 142 are broken in one way each (every problem the C# has occurs), 60 are random.
- 103 names and strings for the ID renaming, the templates, 50 line edits, and 6 lists with equal keys for .NET's sort.
- Every character, and every pair of bytes, through Shift-JIS, compared by hash.

`lua_lang_hostile.rs` has 38 ways of nesting, up to 9,990 levels (valid) and over 10,000 (refused), and chains of 100,000 parts, all
on a thread with 512 KB of stack in a debug build; scripts of up to 1 MB that would be slow if any work were quadratic; and texts cut
at every place.

Compared outside the repository, with the generator's own code writing what the C# says, before the check: 107,238 scripts and
200,000 names, no difference.

- 80,000 random scripts, 37,041 of them valid, about half damaged by a few lost, doubled, swapped or added tokens or characters
- 26,638 damaged copies of the 18 samples and of the 20 scripts in Lua 5.0.2's test folder
- 300 scripts with many uses of a few IDs, for the order .NET's sort leaves equal lines in
- 300 scripts of 1000 random numbers each
- The same with other seeds on earlier states of the code: 137,675 more scripts and 200,000 names, no difference

In these, what the C# throws at was only checked for panics: 23 scripts that end in a backslash (all of it), DefinedFunctions in 479,
and EscapeTrailBytes in 10,568 with a character Shift-JIS doesn't have. As a check of the comparison itself, a stable sort instead
of .NET's gave 34 differences.

A 4 MB script (760,000 tokens) takes 0.14 s to parse and 0.17 s for the readable names in a release build here.

## Unverified

- No script of a game was read: there are none here.
- The code in "Left to wire up" for the decompiler was never compiled, and `set_globals` only has a test with bytecode made by hand.
- Whether the culture comparisons give the same on Windows, whose ICU can be another version. Only the two voicing marks matter.
- The stack the parser needs was measured on Linux: up to 3.8 KB for one level in a debug build and up to 0.7 KB in a release build. The
  thread has 8 KB for each. It never ran on Windows.
