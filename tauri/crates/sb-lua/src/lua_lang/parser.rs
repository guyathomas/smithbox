use super::lexer::{parse_number, tokenize, LuaToken, LuaTokenKind};
use super::problem::{LuaMessage, LuaNear, LuaProblem};
use super::source::LuaSource;
use super::syntax::*;
use std::collections::{HashMap, HashSet};

/// How many statements and values can be inside each other. The C# has no limit and ends with a stack overflow: a value
/// in 1000 parentheses is too much for it, and one of 5000 joined strings (each `..` is inside the one before). Lua's own
/// compiler refuses more than 200, so no script that works comes near this.
const MAX_DEPTH: usize = 10_000;

/// What the parser does on the caller's stack. Scripts that need more are rare, and are parsed again on a thread with
/// enough of it for `MAX_DEPTH`.
const SHALLOW_DEPTH: usize = 50;

/// The parser needs up to 4 KB for one level in a debug build, and less than 1 KB in a release build. Only what is used
/// of this takes memory.
const DEEP_STACK: usize = MAX_DEPTH * 8 * 1024;

/// A named thing a script defines: a function (function X / X.Y = function) or a top-level global value
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuaDefinition {
    /// `None` for a function given to something without a plain name (`acts[1] = function`)
    pub name: Option<String>,
    pub line: usize,
    pub column: usize,
    pub is_function: bool,
    pub is_top_level: bool,
}

#[derive(Debug, Clone, Default)]
pub struct LuaParseResult {
    /// What was parsed
    pub source: LuaSource,

    /// The first syntax problem (Lua reports one), or none
    pub problems: Vec<LuaProblem>,

    /// Tokens without comments, ending with `EndOfFile`
    pub tokens: Vec<LuaToken>,

    /// The syntax tree (`None` when there is a problem)
    pub tree: Option<LuaTree>,

    /// The global names the script assigns, in the order its .luagnl lists them: assignments in the main chunk in line
    /// order, then those inside functions in line order, each name once. (This order is how the compiler emits SETGLOBAL:
    /// the main function first, then nested functions in order.) Only filled in when there are no problems.
    pub globals: Vec<String>,

    /// Up to the problem if there is one, as the next two
    pub definitions: Vec<LuaDefinition>,

    /// Token ranges (first and last, inclusive) of the main chunk's statements
    pub top_level_statements: Vec<(usize, usize)>,

    /// Names declared local in the main chunk (visible to every function after them)
    pub top_level_locals: HashSet<String>,
}

impl LuaParseResult {
    pub fn is_valid(&self) -> bool {
        self.problems.is_empty()
    }

    /// A token's text
    pub fn text(&self, token: &LuaToken) -> &str {
        self.source.text(token)
    }

    /// The line a node starts on
    pub fn line_of(&self, node: &impl LuaNode) -> usize {
        self.tokens.get(node.first()).map_or(0, |token| token.line)
    }

    /// A node's source text (from its first token's start to its last token's end)
    pub fn source_of(&self, node: &impl LuaNode) -> &str {
        match (self.tokens.get(node.first()), self.tokens.get(node.last())) {
            (Some(a), Some(b)) => self.source.slice(a.start, b.end().saturating_sub(a.start)),
            _ => "",
        }
    }
}

/// A Lua 5.0 syntax check (lparser.c's grammar, no code generation). It reports the first error, as Lua does, and from
/// valid source builds the syntax tree and collects what the editor needs: the assigned globals (for .luagnl), definitions
/// (outline and go-to-definition) and the main chunk's statement ranges (for the local renaming).
pub fn parse(text: impl Into<String>) -> LuaParseResult {
    let source = LuaSource::new(text);
    let mut problems = Vec::new();
    let tokens = tokenize(&source, Some(&mut problems), false);

    // The lexer's first problem is the error Lua would report
    if !problems.is_empty() {
        problems.truncate(1);
        return LuaParseResult { source, problems, tokens, ..Default::default() };
    }

    let mut parsed = Parser::run(&source, &tokens, SHALLOW_DEPTH);
    if matches!(&parsed.problem, Some(problem) if problem.message == LuaMessage::TooDeep) {
        std::thread::scope(|scope| {
            let thread = std::thread::Builder::new().stack_size(DEEP_STACK);
            let deep = thread.spawn_scoped(scope, || Parser::run(&source, &tokens, MAX_DEPTH));
            // Without a thread, being too deep is the answer
            if let Some(deep) = deep.ok().and_then(|thread| thread.join().ok()) {
                parsed = deep;
            }
        });
    }

    let Parsed { tree, problem, globals, definitions, top_level_statements, top_level_locals } = parsed;
    LuaParseResult {
        problems: problem.into_iter().collect(),
        tree,
        globals,
        definitions,
        top_level_statements,
        top_level_locals,
        source,
        tokens,
    }
}

/// What the parser adds to a `LuaParseResult`.
#[derive(Default)]
struct Parsed {
    tree: Option<LuaTree>,
    problem: Option<LuaProblem>,
    globals: Vec<String>,
    definitions: Vec<LuaDefinition>,
    top_level_statements: Vec<(usize, usize)>,
    top_level_locals: HashSet<String>,
}

/// Boxed, so that the nested calls need less stack.
type SyntaxResult<T> = Result<T, Box<LuaProblem>>;

struct Parser<'a> {
    source: &'a LuaSource,
    t: &'a [LuaToken],
    p: usize,
    tree: LuaTree,
    result: Parsed,

    /// The names each open scope declares, and how many scopes and declarations each name has
    scopes: Vec<Vec<&'a str>>,
    locals: HashMap<&'a str, usize>,
    function_depth: usize,

    top_globals: Vec<&'a str>,
    nested_globals: Vec<&'a str>,

    depth: usize,
    max_depth: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TargetKind {
    Name,
    Field,
    Call,
    Other,
}

/// What a suffixed expression ends with (a plain name, an indexed field (assignable), a call, or something else), and the
/// tokens it is made of. `is_named` if those are only a name.name… chain, whose text is then a name for definitions.
struct Suffixed {
    expr: ExprId,
    kind: TargetKind,
    is_named: bool,
    first: usize,
    end: usize,
}

const UNARY_PRIORITY: u8 = 8;

/// lparser.c priorities (left, right)
fn binary_priority(t: &LuaToken) -> Option<(u8, u8)> {
    match t.word {
        "+" | "-" => Some((6, 6)),
        "*" | "/" => Some((7, 7)),
        "^" => Some((10, 9)),
        ".." => Some((5, 4)),
        "==" | "~=" | "<" | "<=" | ">" | ">=" => Some((3, 3)),
        "and" => Some((2, 2)),
        "or" => Some((1, 1)),
        _ => None,
    }
}

impl<'a> Parser<'a> {
    fn run(source: &'a LuaSource, tokens: &'a [LuaToken], max_depth: usize) -> Parsed {
        let mut parser = Parser {
            source,
            t: tokens,
            p: 0,
            tree: LuaTree::new(),
            result: Parsed::default(),
            scopes: Vec::new(),
            locals: HashMap::new(),
            function_depth: 0,
            top_globals: Vec::new(),
            nested_globals: Vec::new(),
            depth: 0,
            max_depth,
        };
        match parser.chunk() {
            Ok(main) => {
                parser.tree.set_main(main);
                let mut seen = HashSet::new();
                let globals = parser.top_globals.iter().chain(&parser.nested_globals);
                parser.result.globals = globals.filter(|&&name| seen.insert(name)).map(|&name| name.into()).collect();
                parser.result.tree = Some(parser.tree);
            }
            Err(problem) => parser.result.problem = Some(*problem),
        }
        parser.result
    }

    // --- tokens ---

    /// Never past the end: the last token is `EndOfFile`, which nothing takes
    fn cur(&self) -> &'a LuaToken {
        &self.t[self.p]
    }

    fn next(&mut self) -> &'a LuaToken {
        let token = self.cur();
        self.p += 1;
        token
    }

    fn text(&self, token: &LuaToken) -> &'a str {
        self.source.text(token)
    }

    fn check(&self, s: &str) -> bool {
        self.cur().is(s)
    }

    fn accept(&mut self, s: &str) -> bool {
        if !self.check(s) {
            return false;
        }
        self.p += 1;
        true
    }

    fn expect(&mut self, s: &'static str) -> SyntaxResult<&'a LuaToken> {
        if !self.check(s) {
            return Err(self.error(LuaMessage::Expected { what: s, near: self.describe() }));
        }
        Ok(self.next())
    }

    /// Expects the closing word of a construct; names the line it opened on, as Lua does
    fn expect_match(&mut self, what: &'static str, who: &'static str, line: usize) -> SyntaxResult<()> {
        if self.accept(what) {
            return Ok(());
        }
        let near = self.describe();
        if line == self.cur().line {
            return Err(self.error(LuaMessage::Expected { what, near }));
        }
        Err(self.error(LuaMessage::ExpectedToClose { what, who, line, near }))
    }

    fn expect_name(&mut self) -> SyntaxResult<&'a str> {
        if self.cur().kind != LuaTokenKind::Name {
            return Err(self.error(LuaMessage::ExpectedName(self.describe())));
        }
        let name = self.next();
        Ok(self.text(name))
    }

    fn error(&self, message: LuaMessage) -> Box<LuaProblem> {
        Self::error_at(self.cur(), message)
    }

    fn error_at(at: &LuaToken, message: LuaMessage) -> Box<LuaProblem> {
        Box::new(LuaProblem { line: at.line, column: at.column as isize, message })
    }

    fn describe(&self) -> LuaNear {
        match self.cur().kind {
            LuaTokenKind::EndOfFile => LuaNear::EndOfFile,
            _ => LuaNear::Token(self.text(self.cur()).into()),
        }
    }

    /// A node from its first token to the last one taken
    fn done(&mut self, kind: LuaExprKind, first: usize) -> ExprId {
        let last = first.max(self.p.saturating_sub(1));
        self.tree.add_expr(LuaExpr { first, last, kind })
    }

    fn done_block(&mut self, stats: Vec<StatId>, first: usize) -> BlockId {
        let last = first.max(self.p.saturating_sub(1));
        self.tree.add_block(LuaBlock { first, last, stats })
    }

    /// Before anything that can be inside itself; `depth` goes down again after it
    fn enter(&mut self) -> SyntaxResult<()> {
        self.depth += 1;
        if self.depth > self.max_depth {
            return Err(self.error(LuaMessage::TooDeep));
        }
        Ok(())
    }

    // --- scopes ---

    fn open_scope(&mut self) {
        self.scopes.push(Vec::new());
    }

    fn close_scope(&mut self) {
        for name in self.scopes.pop().unwrap_or_default() {
            if let Some(count) = self.locals.get_mut(name) {
                *count -= 1;
            }
        }
    }

    fn declare(&mut self, name: &'a str) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.push(name);
            *self.locals.entry(name).or_default() += 1;
        }
        if self.function_depth == 0 && self.scopes.len() == 1 {
            self.result.top_level_locals.insert(name.into());
        }
    }

    fn is_local(&self, name: &str) -> bool {
        self.locals.get(name).is_some_and(|&count| count > 0)
    }

    fn assign_global(&mut self, name: &'a str) {
        if self.function_depth == 0 {
            self.top_globals.push(name);
        } else {
            self.nested_globals.push(name);
        }
    }

    // --- grammar ---

    fn chunk(&mut self) -> SyntaxResult<BlockId> {
        let start = self.p;
        self.open_scope();
        let mut stats = Vec::new();
        while !self.block_follows() {
            let first = self.p;
            let (stat, last) = self.statement()?;
            stats.push(stat);
            self.result.top_level_statements.push((first, self.p - 1));
            if last {
                self.must_be_last(first)?;
                break;
            }
        }
        if self.cur().kind != LuaTokenKind::EndOfFile {
            return Err(self.error(LuaMessage::ExpectedEndOfFile(self.describe())));
        }
        self.close_scope();
        Ok(self.done_block(stats, start))
    }

    fn must_be_last(&self, first: usize) -> SyntaxResult<()> {
        if self.block_follows() {
            return Ok(());
        }
        Err(self.error(LuaMessage::MustBeLast(self.t[first].word)))
    }

    fn block_follows(&self) -> bool {
        self.cur().kind == LuaTokenKind::EndOfFile
            || self.check("else")
            || self.check("elseif")
            || self.check("end")
            || self.check("until")
    }

    /// A block in its own scope
    fn block(&mut self) -> SyntaxResult<BlockId> {
        self.open_scope();
        let block = self.block_body()?;
        self.close_scope();
        Ok(block)
    }

    fn block_body(&mut self) -> SyntaxResult<BlockId> {
        self.enter()?;
        let start = self.p;
        let mut stats = Vec::new();
        while !self.block_follows() {
            let first = self.p;
            let (stat, last) = self.statement()?;
            stats.push(stat);
            if last {
                self.must_be_last(first)?;
                break;
            }
        }
        self.depth -= 1;
        Ok(self.done_block(stats, start))
    }

    /// One statement (and its optional ';'); true for return / break, which must end their block
    fn statement(&mut self) -> SyntaxResult<(StatId, bool)> {
        let first = self.p;
        let word = self.cur().word;
        let kind = match word {
            "if" => self.if_statement()?,
            "while" => {
                let line = self.next().line;
                self.expression()?;
                self.expect("do")?;
                let body = self.block()?;
                self.expect_match("end", "while", line)?;
                LuaStatKind::Loop { keyword: "while", body }
            }
            "do" => {
                let line = self.next().line;
                let body = self.block()?;
                self.expect_match("end", "do", line)?;
                LuaStatKind::Loop { keyword: "do", body }
            }
            "for" => self.for_statement()?,
            "repeat" => {
                let line = self.next().line;
                // Lua 5.0: the condition can't see the block's locals
                let body = self.block()?;
                self.expect_match("until", "repeat", line)?;
                self.expression()?;
                LuaStatKind::Loop { keyword: "repeat", body }
            }
            "function" => self.function_statement()?,
            "local" => self.local_statement()?,
            "return" => {
                self.next();
                let has_values = !self.block_follows() && !self.check(";");
                LuaStatKind::Return { values: if has_values { self.expression_list()? } else { Vec::new() } }
            }
            "break" => {
                self.next();
                LuaStatKind::Break
            }
            _ => self.expression_statement()?,
        };

        self.accept(";");
        let last = first.max(self.p - 1);
        Ok((self.tree.add_stat(LuaStat { first, last, kind }), matches!(word, "return" | "break")))
    }

    fn if_statement(&mut self) -> SyntaxResult<LuaStatKind> {
        let line = self.next().line;
        let mut clauses = Vec::new();
        loop {
            let condition = self.expression()?;
            self.expect("then")?;
            clauses.push(LuaClause { condition, body: self.block()? });
            if !self.accept("elseif") {
                break;
            }
        }
        let else_body = if self.accept("else") { Some(self.block()?) } else { None };
        self.expect_match("end", "if", line)?;
        Ok(LuaStatKind::If { clauses, else_body })
    }

    fn for_statement(&mut self) -> SyntaxResult<LuaStatKind> {
        let line = self.next().line;
        let first_name = self.expect_name()?;
        self.open_scope();
        if self.accept("=") {
            self.expression()?;
            self.expect(",")?;
            self.expression()?;
            if self.accept(",") {
                self.expression()?;
            }
            self.declare(first_name);
        } else {
            let mut names = vec![first_name];
            while self.accept(",") {
                names.push(self.expect_name()?);
            }
            if !self.accept("in") {
                return Err(self.error(LuaMessage::ExpectedFor(self.describe())));
            }
            self.expression_list()?;
            for name in names {
                self.declare(name);
            }
        }
        self.expect("do")?;
        let body = self.block()?;
        self.close_scope();
        self.expect_match("end", "for", line)?;
        Ok(LuaStatKind::Loop { keyword: "for", body })
    }

    fn function_statement(&mut self) -> SyntaxResult<LuaStatKind> {
        self.next();
        let at = self.cur();
        let name = self.expect_name()?;
        let mut full = name.to_owned();
        let mut dotted = false;
        while self.accept(".") {
            full.push('.');
            full.push_str(self.expect_name()?);
            dotted = true;
        }
        let method = self.accept(":");
        if method {
            full.push(':');
            full.push_str(self.expect_name()?);
        }
        if !dotted && !method && !self.is_local(name) {
            self.assign_global(name);
        }
        self.define(Some(full.clone()), at, true);
        let function = self.function_body(method, self.p)?;
        Ok(LuaStatKind::Function { name: full, is_local: false, function })
    }

    fn local_statement(&mut self) -> SyntaxResult<LuaStatKind> {
        self.next();
        if self.accept("function") {
            let name = self.expect_name()?;
            self.declare(name);
            let function = self.function_body(false, self.p)?;
            return Ok(LuaStatKind::Function { name: name.into(), is_local: true, function });
        }

        let mut names = vec![self.expect_name()?];
        while self.accept(",") {
            names.push(self.expect_name()?);
        }
        let values = if self.accept("=") { self.expression_list()? } else { Vec::new() };
        for name in &names {
            self.declare(name);
        }
        Ok(LuaStatKind::Local { names: names.into_iter().map(String::from).collect(), values })
    }

    fn define(&mut self, name: Option<String>, at: &LuaToken, is_function: bool) {
        let is_top_level = self.function_depth == 0;
        self.result.definitions.push(LuaDefinition {
            name,
            line: at.line,
            column: at.column,
            is_function,
            is_top_level,
        });
    }

    /// The text of a name.name… chain
    fn dotted_name(&self, target: &Suffixed) -> Option<String> {
        target.is_named.then(|| self.t[target.first..target.end].iter().map(|token| self.text(token)).collect())
    }

    /// A call, or an assignment to one or more variables
    fn expression_statement(&mut self) -> SyntaxResult<LuaStatKind> {
        let target = self.suffixed_expression()?;

        if self.check("=") || self.check(",") {
            let mut targets = vec![target];
            while self.accept(",") {
                targets.push(self.suffixed_expression()?);
            }
            self.expect("=")?;
            let is_function_value = self.check("function");
            let values = self.expression_list()?;

            let is_single = targets.len() == 1;
            for target in &targets {
                let at = &self.t[target.first];
                match target.kind {
                    TargetKind::Call | TargetKind::Other => {
                        return Err(Self::error_at(at, LuaMessage::CannotAssign));
                    }
                    TargetKind::Name => {
                        let name = self.text(at);
                        if !self.is_local(name) {
                            self.assign_global(name);
                            if self.function_depth == 0 {
                                self.define(Some(name.into()), at, is_function_value && is_single);
                            }
                        }
                    }
                    TargetKind::Field if self.function_depth == 0 && is_function_value && is_single => {
                        self.define(self.dotted_name(target), at, true);
                    }
                    TargetKind::Field => {}
                }
            }
            return Ok(LuaStatKind::Assign { targets: targets.iter().map(|target| target.expr).collect(), values });
        }

        if target.kind != TargetKind::Call {
            return Err(Self::error_at(&self.t[target.first], LuaMessage::NotAStatement));
        }
        Ok(LuaStatKind::Call { call: target.expr })
    }

    /// prefixexp { '.' Name | '[' exp ']' | ':' Name args | args }
    fn suffixed_expression(&mut self) -> SyntaxResult<Suffixed> {
        let start = self.p;
        let mut kind;
        let mut expr;

        if self.cur().kind == LuaTokenKind::Name {
            let name = self.expect_name()?;
            kind = TargetKind::Name;
            expr = self.done(LuaExprKind::Name(name.into()), start);
        } else if self.check("(") {
            let line = self.next().line;
            let inner = self.expression()?;
            self.expect_match(")", "(", line)?;
            kind = TargetKind::Other;
            expr = self.done(LuaExprKind::Paren(inner), start);
        } else {
            return Err(self.error(LuaMessage::UnexpectedSymbol(self.describe())));
        }

        let mut is_named = kind == TargetKind::Name;
        loop {
            if self.accept(".") {
                let name = self.expect_name()?.into();
                kind = TargetKind::Field;
                expr = self.done(LuaExprKind::Field { object: expr, name }, start);
                continue;
            }

            if self.check("[") {
                self.next();
                let key = self.expression()?;
                self.expect("]")?;
                kind = TargetKind::Field;
                expr = self.done(LuaExprKind::Index { object: expr, key }, start);
            } else if self.accept(":") {
                let method = Some(self.expect_name()?.into());
                let arguments = self.call_arguments()?;
                kind = TargetKind::Call;
                expr = self.done(LuaExprKind::Call(LuaCall { callee: expr, method, arguments }), start);
            } else if self.check("(") || self.check("{") || self.cur().kind == LuaTokenKind::String {
                let arguments = self.call_arguments()?;
                kind = TargetKind::Call;
                expr = self.done(LuaExprKind::Call(LuaCall { callee: expr, method: None, arguments }), start);
            } else {
                break;
            }
            is_named = false;
        }
        Ok(Suffixed { expr, kind, is_named, first: start, end: self.p })
    }

    fn call_arguments(&mut self) -> SyntaxResult<Vec<ExprId>> {
        let start = self.p;
        if self.cur().kind == LuaTokenKind::String {
            self.next();
            return Ok(vec![self.done(LuaExprKind::String, start)]);
        }
        if self.check("{") {
            return Ok(vec![self.table_constructor()?]);
        }
        let line = self.expect("(")?.line;
        let arguments = if self.check(")") { Vec::new() } else { self.expression_list()? };
        self.expect_match(")", "(", line)?;
        Ok(arguments)
    }

    fn function_body(&mut self, is_method: bool, start: usize) -> SyntaxResult<ExprId> {
        let line = self.cur().line;
        let mut parameters = Vec::new();
        let mut is_vararg = false;
        self.function_depth += 1;
        self.open_scope();
        if is_method {
            self.declare("self");
        }

        self.expect("(")?;
        if !self.check(")") {
            loop {
                if self.accept("...") {
                    // Lua 5.0 varargs arrive in the table 'arg'
                    self.declare("arg");
                    is_vararg = true;
                    break;
                }
                let parameter = self.expect_name()?;
                parameters.push(parameter.into());
                self.declare(parameter);
                if !self.accept(",") {
                    break;
                }
            }
        }
        self.expect(")")?;
        let body = self.block_body()?;
        self.close_scope();
        self.function_depth -= 1;
        self.expect_match("end", "function", line)?;
        Ok(self.done(LuaExprKind::Function(LuaFunction { parameters, is_vararg, body }), start))
    }

    fn expression_list(&mut self) -> SyntaxResult<Vec<ExprId>> {
        let mut list = vec![self.expression()?];
        while self.accept(",") {
            list.push(self.expression()?);
        }
        Ok(list)
    }

    fn expression(&mut self) -> SyntaxResult<ExprId> {
        self.sub_expression(0)
    }

    fn sub_expression(&mut self, limit: u8) -> SyntaxResult<ExprId> {
        self.enter()?;
        let start = self.p;
        let mut left = if self.check("not") || self.check("-") {
            let operator = self.next().word;
            let operand = self.sub_expression(UNARY_PRIORITY)?;
            self.done(LuaExprKind::Unary { operator, operand }, start)
        } else {
            self.simple_expression()?
        };

        while let Some((_, right)) = binary_priority(self.cur()).filter(|&(left, _)| left > limit) {
            let operator = self.next().word;
            let right = self.sub_expression(right)?;
            left = self.done(LuaExprKind::Binary { operator, left, right }, start);
        }
        self.depth -= 1;
        Ok(left)
    }

    fn simple_expression(&mut self) -> SyntaxResult<ExprId> {
        let start = self.p;
        let t = self.cur();
        let kind = match (t.kind, t.word) {
            (LuaTokenKind::Number, _) => LuaExprKind::Number(parse_number(self.text(t)).unwrap_or_default()),
            (LuaTokenKind::String, _) => LuaExprKind::String,
            (_, "nil" | "true" | "false") => LuaExprKind::Constant(t.word),
            (_, "function") => {
                self.next();
                return self.function_body(false, start);
            }
            (_, "{") => return self.table_constructor(),
            (_, "...") => return Err(self.error(LuaMessage::NoVarargExpression)),
            _ => return Ok(self.suffixed_expression()?.expr),
        };
        self.next();
        Ok(self.done(kind, start))
    }

    fn table_constructor(&mut self) -> SyntaxResult<ExprId> {
        let start = self.p;
        let line = self.expect("{")?.line;
        let mut fields = Vec::new();
        while !self.check("}") {
            let mut field = (None, None);
            if self.accept("[") {
                field.0 = Some(self.expression()?);
                self.expect("]")?;
                self.expect("=")?;
            } else if self.cur().kind == LuaTokenKind::Name && self.t[self.p + 1].is("=") {
                field.1 = Some(self.expect_name()?.into());
                self.next();
            }
            fields.push(LuaTableField { key: field.0, name: field.1, value: self.expression()? });

            if !self.accept(",") && !self.accept(";") {
                break;
            }
        }
        self.expect_match("}", "{", line)?;
        Ok(self.done(LuaExprKind::Table(fields), start))
    }
}
