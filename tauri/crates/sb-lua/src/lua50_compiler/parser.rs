//! lparser.c: reads the tokens as statements and expressions, and has their code written as it goes.

use super::code::{Constant, Key, NO_JUMP};
use super::lex::{token2str, LexState, Token};
use super::object::{int2fb, log2};
use super::opcodes::*;
use super::{CompileError, Result, TString, MAX_INT};
use std::collections::{HashMap, HashSet};

/// The registers of a function; the numbers from here on stand for constants (llimits.h).
pub(super) const MAXSTACK: i32 = 250;
const MAXVARS: i32 = 200;
const MAXUPVALUES: i32 = 32;
const MAXPARAMS: i32 = 100;
const LUA_MAXPARSERLEVEL: i32 = 200;

/// All the results of a call.
const LUA_MULTRET: i32 = -1;

/// Where the value of an expression is, in Lua's order: from `Local` to `Indexed` it can be assigned to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd)]
pub(super) enum ExpKind {
    Void,
    Nil,
    True,
    False,
    /// `info` is the index of a constant.
    K,
    /// `info` is a register.
    Local,
    /// `info` is the index of an upvalue.
    Upval,
    /// `info` is the index of the constant with the name.
    Global,
    /// `info` is the table's register and `aux` the key's, or a constant.
    Indexed,
    /// `info` is the position of the jump.
    Jmp,
    /// `info` is the position of an instruction that can put the value in any register.
    Relocable,
    /// `info` is the register with the value.
    NonReloc,
    /// `info` is the position of the call.
    Call,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct ExpDesc {
    pub k: ExpKind,
    pub info: i32,
    pub aux: i32,
    /// The jumps out of the expression when it is true.
    pub t: i32,
    /// The jumps out of the expression when it is false.
    pub f: i32,
}

impl ExpDesc {
    /// What an expression is before it is parsed.
    const VOID: Self = Self::new(ExpKind::Void, 0);

    const fn new(k: ExpKind, info: i32) -> Self {
        Self { k, info, aux: 0, t: NO_JUMP, f: NO_JUMP }
    }

    pub fn hasjumps(&self) -> bool {
        self.t != self.f
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BinOpr {
    Add,
    Sub,
    Mult,
    Div,
    Pow,
    Concat,
    Ne,
    Eq,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum UnOpr {
    Minus,
    Not,
}

/// A compiled function.
#[derive(Debug, Default)]
pub(super) struct Proto {
    pub k: Vec<Constant>,
    pub code: Vec<Instruction>,
    /// The functions defined inside it.
    pub p: Vec<Proto>,
    /// The line of each instruction.
    pub lineinfo: Vec<i32>,
    pub locvars: Vec<LocVar>,
    pub upvalues: Vec<TString>,
    pub line_defined: i32,
    pub numparams: u8,
    pub is_vararg: bool,
    pub maxstacksize: u8,
}

/// A local variable, and where its scope starts and ends.
#[derive(Debug)]
pub(super) struct LocVar {
    pub varname: TString,
    pub startpc: i32,
    pub endpc: i32,
}

/// A block that is being parsed.
struct BlockCnt {
    /// The jumps out of this loop.
    breaklist: i32,
    /// The active local variables outside the block.
    nactvar: i32,
    /// Whether a variable of the block is an upvalue.
    upval: bool,
    /// Whether the block is a loop.
    isbreakable: bool,
}

/// What is known of a function while its code is written.
pub(super) struct FuncState {
    pub f: Proto,
    /// Finds constants in `k`.
    pub h: HashMap<Key, i32>,
    /// The function around it.
    prev: Option<Box<FuncState>>,
    /// The blocks around the current position, innermost last.
    bl: Vec<BlockCnt>,
    /// The position the next instruction goes to.
    pub pc: i32,
    /// The position of the last jump target.
    pub lasttarget: i32,
    /// The jumps that wait for the instruction at `pc`.
    pub jpc: i32,
    /// The first free register.
    pub freereg: i32,
    /// The number of active local variables.
    pub nactvar: i32,
    /// Where the function around it has each upvalue: a local variable or an upvalue of its own.
    upvalues: Vec<ExpDesc>,
    /// The index in `locvars` of each active local variable, and of those being declared.
    actvar: Vec<usize>,
    /// For the lists of jumps that were added to: a jump further along (see `concat`).
    pub tails: HashMap<i32, i32>,
}

impl FuncState {
    fn new() -> Box<Self> {
        Box::new(Self {
            // Registers 0 and 1 are always valid
            f: Proto { maxstacksize: 2, ..Proto::default() },
            h: HashMap::new(),
            prev: None,
            bl: Vec::new(),
            pc: 0,
            lasttarget: 0,
            jpc: NO_JUMP,
            freereg: 0,
            nactvar: 0,
            upvalues: Vec::new(),
            actvar: Vec::new(),
            tails: HashMap::new(),
        })
    }

    /// The local variable in a register.
    fn getlocvar(&mut self, i: i32) -> &mut LocVar {
        &mut self.f.locvars[self.actvar[i as usize]]
    }

    fn searchvar(&self, n: &TString) -> Option<i32> {
        (0..self.nactvar).rev().find(|&i| self.f.locvars[self.actvar[i as usize]].varname == *n)
    }

    /// Notes that a block's variable is used by a function inside it.
    fn markupval(&mut self, level: i32) {
        if let Some(bl) = self.bl.iter_mut().rev().find(|bl| bl.nactvar <= level) {
            bl.upval = true;
        }
    }
}

fn indexupvalue(ls: &LexState, fs: &mut FuncState, name: &TString, v: &ExpDesc) -> Result<i32> {
    if let Some(i) = fs.upvalues.iter().position(|u| u.k == v.k && u.info == v.info) {
        return Ok(i as i32);
    }
    let nups = fs.upvalues.len() as i32;
    ls.checklimit(nups + 1, MAXUPVALUES, "upvalues")?;
    fs.f.upvalues.push(name.clone());
    fs.upvalues.push(*v);
    Ok(nups)
}

/// Finds a variable in a function or those around it; if none has it, it is global.
fn singlevaraux(ls: &LexState, fs: &mut FuncState, n: &TString, base: bool) -> Result<ExpDesc> {
    // Is it at the current level?
    if let Some(v) = fs.searchvar(n) {
        if !base {
            fs.markupval(v); // The function inside will use it as an upvalue
        }
        return Ok(ExpDesc::new(ExpKind::Local, v));
    }
    let mut var = match &mut fs.prev {
        Some(prev) => singlevaraux(ls, prev, n, false)?,
        None => ExpDesc::new(ExpKind::Global, NO_REG),
    };
    if var.k != ExpKind::Global {
        var.info = indexupvalue(ls, fs, n, &var)?;
        var.k = ExpKind::Upval; // An upvalue at this level
    } else if base {
        var.info = fs.string_k(n)?;
    }
    Ok(var)
}

pub(super) struct Parser<'a> {
    pub ls: LexState<'a>,
    /// The current function.
    pub fs: Box<FuncState>,
    /// How deep statements and expressions are nested.
    nestlevel: i32,
}

/// Compiles a source as the function that a script is.
pub(super) fn parser(source: &[u8], name: &[u8]) -> Result<Proto> {
    let mut parser = Parser { ls: LexState::new(source, name), fs: FuncState::new(), nestlevel: 0 };
    parser.next()?; // Reads the first token
    parser.chunk()?;
    if parser.ls.t != Token::Eos {
        return Err(parser.ls.syntaxerror("<eof> expected"));
    }
    parser.finish_func()?;
    Ok(parser.fs.f)
}

/// A table constructor that is being parsed.
struct ConsControl {
    /// The last item that was read.
    v: ExpDesc,
    /// The table's register.
    t: i32,
    /// The number of items with a name. Lua leaves out those with a key in brackets.
    nh: i32,
    /// The number of items without a key.
    na: i32,
    /// How many of these wait to be stored.
    tostore: i32,
}

impl Parser<'_> {
    fn enterlevel(&mut self) -> Result<()> {
        self.nestlevel += 1;
        if self.nestlevel > LUA_MAXPARSERLEVEL {
            return Err(self.ls.syntaxerror("too many syntax levels"));
        }
        Ok(())
    }

    fn leavelevel(&mut self) {
        self.nestlevel -= 1;
    }

    fn next(&mut self) -> Result<()> {
        self.ls.lastline = self.ls.linenumber;
        self.ls.t = match self.ls.lookahead.take() {
            Some(token) => token,
            None => self.ls.lex()?,
        };
        Ok(())
    }

    fn error_expected(&self, token: &Token) -> Box<CompileError> {
        self.ls.syntaxerror([b"`", &*token2str(token), b"' expected"].concat())
    }

    fn testnext(&mut self, c: &Token) -> Result<bool> {
        if self.ls.t == *c {
            self.next()?;
            return Ok(true);
        }
        Ok(false)
    }

    fn check(&mut self, c: &Token) -> Result<()> {
        if self.testnext(c)? {
            Ok(())
        } else {
            Err(self.error_expected(c))
        }
    }

    /// Takes the token that ends what another one started.
    fn check_match(&mut self, what: &Token, who: &Token, line: i32) -> Result<()> {
        if self.testnext(what)? {
            Ok(())
        } else if line == self.ls.linenumber {
            Err(self.error_expected(what))
        } else {
            let line = format!("' at line {line})");
            let what = token2str(what);
            let who = token2str(who);
            Err(self.ls.syntaxerror([b"`", &*what, b"' expected (to close `", &who, line.as_bytes()].concat()))
        }
    }

    fn str_checkname(&mut self) -> Result<TString> {
        let Token::Name(name) = &self.ls.t else {
            return Err(self.ls.syntaxerror("<name> expected"));
        };
        let name = name.clone();
        self.next()?;
        Ok(name)
    }

    fn codestring(&mut self, e: &mut ExpDesc, s: &TString) -> Result<()> {
        *e = ExpDesc::new(ExpKind::K, self.fs.string_k(s)?);
        Ok(())
    }

    fn checkname(&mut self, e: &mut ExpDesc) -> Result<()> {
        let name = self.str_checkname()?;
        self.codestring(e, &name)
    }

    /// Declares the `n`th variable of a list; it is active from `adjustlocalvars` on.
    fn new_localvar(&mut self, varname: TString, n: i32) -> Result<()> {
        let fs = &mut self.fs;
        self.ls.checklimit(fs.nactvar + n + 1, MAXVARS, "local variables")?;
        fs.actvar.truncate((fs.nactvar + n) as usize);
        fs.actvar.push(fs.f.locvars.len());
        fs.f.locvars.push(LocVar { varname, startpc: 0, endpc: 0 });
        Ok(())
    }

    fn adjustlocalvars(&mut self, nvars: i32) {
        let pc = self.fs.pc;
        for _ in 0..nvars {
            let i = self.fs.nactvar;
            self.fs.getlocvar(i).startpc = pc;
            self.fs.nactvar += 1;
        }
    }

    fn removevars(&mut self, tolevel: i32) {
        let pc = self.fs.pc;
        while self.fs.nactvar > tolevel {
            self.fs.nactvar -= 1;
            let i = self.fs.nactvar;
            self.fs.getlocvar(i).endpc = pc;
        }
    }

    fn new_localvarstr(&mut self, name: &str, n: i32) -> Result<()> {
        self.new_localvar(name.as_bytes().into(), n)
    }

    fn create_local(&mut self, name: &str) -> Result<()> {
        self.new_localvarstr(name, 0)?;
        self.adjustlocalvars(1);
        Ok(())
    }

    fn singlevar(&mut self, var: &mut ExpDesc) -> Result<()> {
        let varname = self.str_checkname()?;
        *var = singlevaraux(&self.ls, &mut self.fs, &varname, true)?;
        Ok(())
    }

    fn adjust_assign(&mut self, nvars: i32, nexps: i32, e: &mut ExpDesc) -> Result<()> {
        let mut extra = nvars - nexps;
        if e.k == ExpKind::Call {
            extra += 1; // Includes the call itself
            if extra <= 0 {
                extra = 0;
            } else {
                self.reserveregs(extra - 1)?;
            }
            self.setcallreturns(e, extra); // The call provides the difference
        } else {
            if e.k != ExpKind::Void {
                self.exp2nextreg(e)?; // Closes the last expression
            }
            if extra > 0 {
                let reg = self.fs.freereg;
                self.reserveregs(extra)?;
                self.nil(reg, extra)?;
            }
        }
        Ok(())
    }

    fn code_params(&mut self, nparams: i32, dots: bool) -> Result<()> {
        self.adjustlocalvars(nparams);
        self.ls.checklimit(self.fs.nactvar, MAXPARAMS, "parameters")?;
        self.fs.f.numparams = self.fs.nactvar as u8;
        self.fs.f.is_vararg = dots;
        if dots {
            self.create_local("arg")?;
        }
        self.reserveregs(self.fs.nactvar) // Reserves registers for the parameters
    }

    fn enterblock(&mut self, isbreakable: bool) {
        let nactvar = self.fs.nactvar;
        self.fs.bl.push(BlockCnt { breaklist: NO_JUMP, nactvar, upval: false, isbreakable });
    }

    fn leaveblock(&mut self) -> Result<()> {
        let Some(bl) = self.fs.bl.pop() else { return Ok(()) };
        self.removevars(bl.nactvar);
        if bl.upval {
            self.code_abc(OpCode::Close, bl.nactvar, 0, 0)?;
        }
        self.fs.freereg = self.fs.nactvar; // Frees registers
        self.patchtohere(bl.breaklist)
    }

    fn pushclosure(&mut self, func: FuncState, v: &mut ExpDesc) -> Result<()> {
        let index = self.fs.f.p.len() as i32;
        if index >= MAXARG_BX {
            return Err(CompileError::new("constant table overflow"));
        }
        self.fs.f.p.push(func.f);
        *v = ExpDesc::new(ExpKind::Relocable, self.code_abx(OpCode::Closure, 0, index)?);
        for upvalue in &func.upvalues {
            let o = if upvalue.k == ExpKind::Local { OpCode::Move } else { OpCode::GetUpval };
            self.code_abc(o, 0, upvalue.info, 0)?;
        }
        Ok(())
    }

    fn open_func(&mut self) {
        let prev = std::mem::replace(&mut self.fs, FuncState::new());
        self.fs.prev = Some(prev);
    }

    /// What is left to do for a function at its end.
    fn finish_func(&mut self) -> Result<()> {
        self.removevars(0);
        self.code_abc(OpCode::Return, 0, 1, 0)?; // The final return
        Ok(())
    }

    /// Ends the current function and goes back to the one around it.
    fn close_func(&mut self, v: &mut ExpDesc) -> Result<()> {
        self.finish_func()?;
        if let Some(prev) = self.fs.prev.take() {
            let func = std::mem::replace(&mut self.fs, prev);
            self.pushclosure(*func, v)?;
        }
        Ok(())
    }

    // Grammar rules

    /// field -> ['.' | ':'] NAME
    fn field(&mut self, v: &mut ExpDesc) -> Result<()> {
        self.exp2anyreg(v)?;
        self.next()?; // Skips the dot or colon
        let mut key = ExpDesc::VOID;
        self.checkname(&mut key)?;
        self.indexed(v, &mut key)
    }

    /// index -> '[' expr ']'
    fn index(&mut self, v: &mut ExpDesc) -> Result<()> {
        self.next()?; // Skips the '['
        self.expr(v)?;
        self.exp2val(v)?;
        self.check(&Token::Char(b']'))
    }

    /// recfield -> (NAME | '[' exp1 ']') = exp1
    fn recfield(&mut self, cc: &mut ConsControl) -> Result<()> {
        let reg = self.fs.freereg;
        let mut key = ExpDesc::VOID;
        if let Token::Name(_) = self.ls.t {
            self.ls.checklimit(cc.nh, MAX_INT, "items in a constructor")?;
            cc.nh += 1;
            self.checkname(&mut key)?;
        } else {
            self.index(&mut key)?;
        }
        self.check(&Token::Char(b'='))?;
        self.exp2rk(&mut key)?;
        let mut val = ExpDesc::VOID;
        self.expr(&mut val)?;
        self.store_field(cc.t, &mut key, &mut val)?;
        self.fs.freereg = reg; // Frees registers
        Ok(())
    }

    fn store_field(&mut self, table: i32, key: &mut ExpDesc, val: &mut ExpDesc) -> Result<()> {
        let key = self.exp2rk(key)?;
        let val = self.exp2rk(val)?;
        self.code_abc(OpCode::SetTable, table, key, val)?;
        Ok(())
    }

    fn closelistfield(&mut self, cc: &mut ConsControl) -> Result<()> {
        if cc.v.k == ExpKind::Void {
            return Ok(()); // There is no list item
        }
        self.exp2nextreg(&mut cc.v)?;
        cc.v.k = ExpKind::Void;
        if cc.tostore == LFIELDS_PER_FLUSH {
            self.code_abx(OpCode::SetList, cc.t, cc.na - 1)?;
            cc.tostore = 0; // No more items wait
            self.fs.freereg = cc.t + 1; // Frees registers
        }
        Ok(())
    }

    fn lastlistfield(&mut self, cc: &mut ConsControl) -> Result<()> {
        if cc.tostore == 0 {
            return Ok(());
        }
        if cc.v.k == ExpKind::Call {
            self.setcallreturns(&mut cc.v, LUA_MULTRET);
            self.code_abx(OpCode::SetListO, cc.t, cc.na - 1)?;
        } else {
            if cc.v.k != ExpKind::Void {
                self.exp2nextreg(&mut cc.v)?;
            }
            self.code_abx(OpCode::SetList, cc.t, cc.na - 1)?;
        }
        self.fs.freereg = cc.t + 1; // Frees registers
        Ok(())
    }

    fn listfield(&mut self, cc: &mut ConsControl) -> Result<()> {
        self.expr(&mut cc.v)?;
        self.ls.checklimit(cc.na, MAXARG_BX, "items in a constructor")?;
        cc.na += 1;
        cc.tostore += 1;
        Ok(())
    }

    /// constructor -> '{' [ (recfield | listfield) { (',' | ';') (recfield | listfield) } ] '}'
    fn constructor(&mut self, t: &mut ExpDesc) -> Result<()> {
        let line = self.ls.linenumber;
        let pc = self.code_abc(OpCode::NewTable, 0, 0, 0)?;
        *t = ExpDesc::new(ExpKind::Relocable, pc);
        self.exp2nextreg(t)?; // Fixes it at the top of the stack
        let mut cc = ConsControl { v: ExpDesc::VOID, t: t.info, nh: 0, na: 0, tostore: 0 };
        self.check(&Token::Char(b'{'))?;
        loop {
            self.testnext(&Token::Char(b';'))?; // Only for compatibility
            if self.ls.t == Token::Char(b'}') {
                break;
            }
            self.closelistfield(&mut cc)?;
            match self.ls.t {
                // Can be either
                Token::Name(_) => {
                    let lookahead = self.ls.lex()?;
                    let expression = lookahead != Token::Char(b'=');
                    self.ls.lookahead = Some(lookahead);
                    if expression {
                        self.listfield(&mut cc)?;
                    } else {
                        self.recfield(&mut cc)?;
                    }
                }
                Token::Char(b'[') => self.recfield(&mut cc)?,
                _ => self.listfield(&mut cc)?,
            }
            if !self.testnext(&Token::Char(b','))? && !self.testnext(&Token::Char(b';'))? {
                break;
            }
        }
        self.check_match(&Token::Char(b'}'), &Token::Char(b'{'), line)?;
        self.lastlistfield(&mut cc)?;
        let new_table = self.fs.instruction_mut(pc);
        setarg_b(new_table, int2fb(cc.na)); // The array's initial size
        setarg_c(new_table, log2(cc.nh) + 1); // The table's initial size
        Ok(())
    }

    /// parlist -> [ param { ',' param } ]
    fn parlist(&mut self) -> Result<()> {
        let mut nparams = 0;
        let mut dots = false;
        // Is it not empty?
        if self.ls.t != Token::Char(b')') {
            loop {
                match self.ls.t {
                    Token::Dots => {
                        dots = true;
                        self.next()?;
                    }
                    Token::Name(_) => {
                        let name = self.str_checkname()?;
                        self.new_localvar(name, nparams)?;
                        nparams += 1;
                    }
                    _ => return Err(self.ls.syntaxerror("<name> or `...' expected")),
                }
                if dots || !self.testnext(&Token::Char(b','))? {
                    break;
                }
            }
        }
        self.code_params(nparams, dots)
    }

    /// body -> '(' parlist ')' chunk END
    fn body(&mut self, e: &mut ExpDesc, needself: bool, line: i32) -> Result<()> {
        self.open_func();
        self.fs.f.line_defined = line;
        self.check(&Token::Char(b'('))?;
        if needself {
            self.create_local("self")?;
        }
        self.parlist()?;
        self.check(&Token::Char(b')'))?;
        self.chunk()?;
        self.check_match(&Token::End, &Token::Function, line)?;
        self.close_func(e)
    }

    /// explist1 -> expr { ',' expr }
    fn explist1(&mut self, v: &mut ExpDesc) -> Result<i32> {
        let mut n = 1; // At least one expression
        self.expr(v)?;
        while self.testnext(&Token::Char(b','))? {
            self.exp2nextreg(v)?;
            self.expr(v)?;
            n += 1;
        }
        Ok(n)
    }

    fn funcargs(&mut self, f: &mut ExpDesc) -> Result<()> {
        let mut args = ExpDesc::VOID;
        let line = self.ls.linenumber;
        match &self.ls.t {
            // funcargs -> '(' [ explist1 ] ')'
            Token::Char(b'(') => {
                if line != self.ls.lastline {
                    return Err(self.ls.syntaxerror("ambiguous syntax (function call x new statement)"));
                }
                self.next()?;
                // Is the list not empty?
                if self.ls.t != Token::Char(b')') {
                    self.explist1(&mut args)?;
                    self.setcallreturns(&mut args, LUA_MULTRET);
                }
                self.check_match(&Token::Char(b')'), &Token::Char(b'('), line)?;
            }
            // funcargs -> constructor
            Token::Char(b'{') => self.constructor(&mut args)?,
            // funcargs -> STRING
            Token::String(s) => {
                let s = s.clone();
                self.codestring(&mut args, &s)?;
                self.next()?;
            }
            _ => return Err(self.ls.syntaxerror("function arguments expected")),
        }
        self.call(f, &mut args, line)
    }

    fn call(&mut self, f: &mut ExpDesc, args: &mut ExpDesc, line: i32) -> Result<()> {
        let base = f.info; // The first register of the call
        let nparams = if args.k == ExpKind::Call {
            LUA_MULTRET // An open call
        } else {
            if args.k != ExpKind::Void {
                self.exp2nextreg(args)?; // Closes the last argument
            }
            self.fs.freereg - (base + 1)
        };
        *f = ExpDesc::new(ExpKind::Call, self.code_abc(OpCode::Call, base, nparams + 1, 2)?);
        self.fixline(line);
        // The call removes the function and the arguments, and leaves one result (unless changed)
        self.fs.freereg = base + 1;
        Ok(())
    }

    /// prefixexp -> NAME | '(' expr ')'
    fn prefixexp(&mut self, v: &mut ExpDesc) -> Result<()> {
        match self.ls.t {
            Token::Char(b'(') => {
                let line = self.ls.linenumber;
                self.next()?;
                self.expr(v)?;
                self.check_match(&Token::Char(b')'), &Token::Char(b'('), line)?;
                self.dischargevars(v)
            }
            Token::Name(_) => self.singlevar(v),
            _ => Err(self.ls.syntaxerror("unexpected symbol")),
        }
    }

    /// primaryexp -> prefixexp { '.' NAME | '[' exp ']' | ':' NAME funcargs | funcargs }
    fn primaryexp(&mut self, v: &mut ExpDesc) -> Result<()> {
        self.prefixexp(v)?;
        loop {
            match self.ls.t {
                Token::Char(b'.') => self.field(v)?,
                Token::Char(b'[') => {
                    self.exp2anyreg(v)?;
                    let mut key = ExpDesc::VOID;
                    self.index(&mut key)?;
                    self.indexed(v, &mut key)?;
                }
                Token::Char(b':') => {
                    self.next()?;
                    let mut key = ExpDesc::VOID;
                    self.checkname(&mut key)?;
                    self.self_op(v, &mut key)?;
                    self.funcargs(v)?;
                }
                Token::Char(b'(' | b'{') | Token::String(_) => {
                    self.exp2nextreg(v)?;
                    self.funcargs(v)?;
                }
                _ => return Ok(()),
            }
        }
    }

    /// simpleexp -> NUMBER | STRING | NIL | TRUE | FALSE | constructor | FUNCTION body | primaryexp
    fn simpleexp(&mut self, v: &mut ExpDesc) -> Result<()> {
        match &self.ls.t {
            Token::Number(r) => {
                let r = *r;
                *v = ExpDesc::new(ExpKind::K, self.fs.number_k(r)?);
            }
            Token::String(s) => {
                let s = s.clone();
                self.codestring(v, &s)?;
            }
            Token::Nil => *v = ExpDesc::new(ExpKind::Nil, 0),
            Token::True => *v = ExpDesc::new(ExpKind::True, 0),
            Token::False => *v = ExpDesc::new(ExpKind::False, 0),
            Token::Char(b'{') => return self.constructor(v),
            Token::Function => {
                self.next()?;
                return self.body(v, false, self.ls.linenumber);
            }
            _ => return self.primaryexp(v),
        }
        self.next()
    }

    fn getunopr(&self) -> Option<UnOpr> {
        match self.ls.t {
            Token::Not => Some(UnOpr::Not),
            Token::Char(b'-') => Some(UnOpr::Minus),
            _ => None,
        }
    }

    fn getbinopr(&self) -> Option<BinOpr> {
        Some(match self.ls.t {
            Token::Char(b'+') => BinOpr::Add,
            Token::Char(b'-') => BinOpr::Sub,
            Token::Char(b'*') => BinOpr::Mult,
            Token::Char(b'/') => BinOpr::Div,
            Token::Char(b'^') => BinOpr::Pow,
            Token::Concat => BinOpr::Concat,
            Token::Ne => BinOpr::Ne,
            Token::Eq => BinOpr::Eq,
            Token::Char(b'<') => BinOpr::Lt,
            Token::Le => BinOpr::Le,
            Token::Char(b'>') => BinOpr::Gt,
            Token::Ge => BinOpr::Ge,
            Token::And => BinOpr::And,
            Token::Or => BinOpr::Or,
            _ => return None,
        })
    }

    /// subexpr -> (simplexep | unop subexpr) { binop subexpr }, where each binop has a priority higher than `limit`.
    /// Gives the first operator it leaves.
    fn subexpr(&mut self, v: &mut ExpDesc, limit: i32) -> Result<Option<BinOpr>> {
        self.enterlevel()?;
        if let Some(uop) = self.getunopr() {
            self.next()?;
            self.subexpr(v, UNARY_PRIORITY)?;
            self.prefix(uop, v)?;
        } else {
            self.simpleexp(v)?;
        }
        // Goes on while operators have priorities higher than `limit`
        let mut op = self.getbinopr();
        while let Some(binop) = op {
            let (left, right) = priority(binop);
            if left <= limit {
                break;
            }
            let mut v2 = ExpDesc::VOID;
            self.next()?;
            self.infix(binop, v)?;
            // Reads the expression with a higher priority
            op = self.subexpr(&mut v2, right)?;
            self.posfix(binop, v, &mut v2)?;
        }
        self.leavelevel();
        Ok(op)
    }

    fn expr(&mut self, v: &mut ExpDesc) -> Result<()> {
        self.subexpr(v, -1)?;
        Ok(())
    }

    // Rules for statements

    fn block_follow(&self) -> bool {
        matches!(self.ls.t, Token::Else | Token::ElseIf | Token::End | Token::Until | Token::Eos)
    }

    /// block -> chunk
    fn block(&mut self) -> Result<()> {
        self.enterblock(false);
        self.chunk()?;
        self.leaveblock()
    }

    /// Checks whether a local variable that is assigned to is needed by an assignment to a table before it. If so,
    /// those use a copy with its old value.
    fn check_conflict(&mut self, lh: &mut [ExpDesc], v: &ExpDesc) -> Result<()> {
        let extra = self.fs.freereg; // Where the copy would go
        let mut conflict = false;
        for var in lh.iter_mut().filter(|var| var.k == ExpKind::Indexed) {
            if var.info == v.info {
                conflict = true;
                var.info = extra;
            }
            if var.aux == v.info {
                conflict = true;
                var.aux = extra;
            }
        }
        if conflict {
            self.code_abc(OpCode::Move, self.fs.freereg, v.info, 0)?; // Makes the copy
            self.reserveregs(1)?;
        }
        Ok(())
    }

    /// assignment -> { ',' primaryexp } '=' explist1, after a first primaryexp. A loop here, since C's recursion has
    /// no limit but the stack.
    fn assignment(&mut self, v: ExpDesc) -> Result<()> {
        // The variables on the left side, and the registers they use, which spares most searches for conflicts
        let mut lh = vec![v];
        let mut registers = HashSet::from([v.info, v.aux]);
        loop {
            if !lh.last().is_some_and(|v| (ExpKind::Local..=ExpKind::Indexed).contains(&v.k)) {
                return Err(self.ls.syntaxerror("syntax error"));
            }
            if !self.testnext(&Token::Char(b','))? {
                break;
            }
            let mut nv = ExpDesc::VOID;
            self.primaryexp(&mut nv)?;
            if nv.k == ExpKind::Local && registers.remove(&nv.info) {
                registers.insert(self.fs.freereg);
                self.check_conflict(&mut lh, &nv)?;
            }
            if nv.k == ExpKind::Indexed {
                registers.extend([nv.info, nv.aux]);
            }
            lh.push(nv);
        }
        let nvars = lh.len().min(MAX_INT as usize) as i32;
        let mut e = ExpDesc::VOID;
        self.check(&Token::Char(b'='))?;
        let nexps = self.explist1(&mut e)?;
        if nexps != nvars {
            self.adjust_assign(nvars, nexps, &mut e)?;
            if nexps > nvars {
                self.fs.freereg -= nexps - nvars; // Removes extra values
            }
        } else if let Some(last) = lh.pop() {
            self.setcallreturns(&mut e, 1); // Closes the last expression
            self.storevar(&last, &mut e)?;
        }
        for var in lh.iter().rev() {
            e = ExpDesc::new(ExpKind::NonReloc, self.fs.freereg - 1); // The default assignment
            self.storevar(var, &mut e)?;
        }
        Ok(())
    }

    /// cond -> exp
    fn cond(&mut self, v: &mut ExpDesc) -> Result<()> {
        self.expr(v)?;
        if v.k == ExpKind::Nil {
            v.k = ExpKind::False; // All that is false is equal here
        }
        self.goiftrue(v)?;
        self.patchtohere(v.t)
    }

    /// whilestat -> WHILE cond DO block END, with the code of the condition moved behind the block, which saves a jump
    /// in the loop.
    fn whilestat(&mut self, line: i32) -> Result<()> {
        self.next()?; // Skips WHILE
        let whileinit = self.jump()?; // Jumps to the condition
        let expinit = self.getlabel();
        let mut v = ExpDesc::VOID;
        self.expr(&mut v)?;
        if v.k == ExpKind::K {
            v.k = ExpKind::True; // All that is true is equal here
        }
        let lineexp = self.ls.linenumber;
        self.goiffalse(&mut v)?;
        v.f = self.concat(v.f, self.fs.jpc)?;
        self.fs.jpc = NO_JUMP;
        if self.fs.pc - expinit > MAXEXPWHILE {
            return Err(self.ls.syntaxerror("`while' condition too complex"));
        }
        // Takes the condition's code out
        let codeexp = self.fs.f.code.split_off(expinit as usize);
        self.fs.pc = expinit;
        self.fs.tails.clear();
        self.enterblock(true);
        self.check(&Token::Do)?;
        let blockinit = self.getlabel();
        self.block()?;
        self.patchtohere(whileinit)?; // The first jump goes to here

        // Moves the condition's code back
        let moved = self.fs.pc - expinit;
        if v.t != NO_JUMP {
            v.t += moved;
        }
        if v.f != NO_JUMP {
            v.f += moved;
        }
        for i in codeexp {
            self.code(i, lineexp)?;
        }
        self.check_match(&Token::End, &Token::While, line)?;
        self.leaveblock()?;
        self.patchlist(v.t, blockinit)?; // While true, goes back to the loop
        self.patchtohere(v.f) // When false, the loop is over
    }

    /// repeatstat -> REPEAT block UNTIL cond
    fn repeatstat(&mut self, line: i32) -> Result<()> {
        let repeat_init = self.getlabel();
        self.enterblock(true);
        self.next()?;
        self.block()?;
        self.check_match(&Token::Until, &Token::Repeat, line)?;
        let mut v = ExpDesc::VOID;
        self.cond(&mut v)?;
        self.patchlist(v.f, repeat_init)?;
        self.leaveblock()
    }

    fn exp1(&mut self) -> Result<()> {
        let mut e = ExpDesc::VOID;
        self.expr(&mut e)?;
        self.exp2nextreg(&mut e)
    }

    fn forbody(&mut self, base: i32, line: i32, nvars: i32, isnum: bool) -> Result<()> {
        self.adjustlocalvars(nvars); // The scope of all variables
        self.check(&Token::Do)?;
        self.enterblock(true); // The loop's block
        let prep = self.getlabel();
        self.block()?;
        self.patchtohere(prep - 1)?;
        let endfor = if isnum {
            self.code_asbx(OpCode::ForLoop, base, NO_JUMP)?
        } else {
            self.code_abc(OpCode::TForLoop, base, 0, nvars - 3)?
        };
        self.fixline(line); // Pretends that the loop starts here
        let back = if isnum { endfor } else { self.jump()? };
        self.patchlist(back, prep)?;
        self.leaveblock()
    }

    /// fornum -> NAME = exp1,exp1[,exp1] DO body
    fn fornum(&mut self, varname: TString, line: i32) -> Result<()> {
        let base = self.fs.freereg;
        self.new_localvar(varname, 0)?;
        self.new_localvarstr("(for limit)", 1)?;
        self.new_localvarstr("(for step)", 2)?;
        self.check(&Token::Char(b'='))?;
        self.exp1()?; // The first value
        self.check(&Token::Char(b','))?;
        self.exp1()?; // The limit
        if self.testnext(&Token::Char(b','))? {
            self.exp1()?; // The step
        } else {
            let one = self.fs.number_k(1.0)?;
            self.code_abx(OpCode::LoadK, self.fs.freereg, one)?;
            self.reserveregs(1)?;
        }
        let freereg = self.fs.freereg;
        self.code_abc(OpCode::Sub, freereg - 3, freereg - 3, freereg - 1)?;
        self.jump()?;
        self.forbody(base, line, 3, true)
    }

    /// forlist -> NAME {,NAME} IN explist1 DO body
    fn forlist(&mut self, indexname: TString) -> Result<()> {
        let base = self.fs.freereg;
        self.new_localvarstr("(for generator)", 0)?;
        self.new_localvarstr("(for state)", 1)?;
        self.new_localvar(indexname, 2)?;
        let mut nvars = 3;
        while self.testnext(&Token::Char(b','))? {
            let name = self.str_checkname()?;
            self.new_localvar(name, nvars)?;
            nvars += 1;
        }
        self.check(&Token::In)?;
        let line = self.ls.linenumber;
        let mut e = ExpDesc::VOID;
        let nexps = self.explist1(&mut e)?;
        self.adjust_assign(nvars, nexps, &mut e)?;
        self.checkstack(3)?; // More room to call the generator
        self.code_asbx(OpCode::TForPrep, base, NO_JUMP)?;
        self.forbody(base, line, nvars, false)
    }

    /// forstat -> fornum | forlist
    fn forstat(&mut self, line: i32) -> Result<()> {
        self.enterblock(false); // The block of the variables
        self.next()?; // Skips FOR
        let varname = self.str_checkname()?; // The first variable's name
        match self.ls.t {
            Token::Char(b'=') => self.fornum(varname, line)?,
            Token::Char(b',') | Token::In => self.forlist(varname)?,
            _ => return Err(self.ls.syntaxerror("`=' or `in' expected")),
        }
        self.check_match(&Token::End, &Token::For, line)?;
        self.leaveblock()
    }

    /// test_then_block -> [IF | ELSEIF] cond THEN block
    fn test_then_block(&mut self, v: &mut ExpDesc) -> Result<()> {
        self.next()?; // Skips IF or ELSEIF
        self.cond(v)?;
        self.check(&Token::Then)?;
        self.block()
    }

    /// ifstat -> IF cond THEN block {ELSEIF cond THEN block} [ELSE block] END
    fn ifstat(&mut self, line: i32) -> Result<()> {
        let mut v = ExpDesc::VOID;
        let mut escapelist = NO_JUMP;
        self.test_then_block(&mut v)?;
        while self.ls.t == Token::ElseIf {
            let jump = self.jump()?;
            escapelist = self.concat(escapelist, jump)?;
            self.patchtohere(v.f)?;
            self.test_then_block(&mut v)?;
        }
        if self.ls.t == Token::Else {
            let jump = self.jump()?;
            escapelist = self.concat(escapelist, jump)?;
            self.patchtohere(v.f)?;
            self.next()?; // Skips ELSE, after the patch for correct lines
            self.block()?;
        } else {
            escapelist = self.concat(escapelist, v.f)?;
        }
        self.patchtohere(escapelist)?;
        self.check_match(&Token::End, &Token::If, line)
    }

    fn localfunc(&mut self) -> Result<()> {
        let name = self.str_checkname()?;
        self.new_localvar(name, 0)?;
        let v = ExpDesc::new(ExpKind::Local, self.fs.freereg);
        self.reserveregs(1)?;
        self.adjustlocalvars(1);
        let mut b = ExpDesc::VOID;
        self.body(&mut b, false, self.ls.linenumber)?;
        self.storevar(&v, &mut b)?;
        // Debuggers only see the variable from here on
        let (pc, i) = (self.fs.pc, self.fs.nactvar - 1);
        self.fs.getlocvar(i).startpc = pc;
        Ok(())
    }

    /// stat -> LOCAL NAME {',' NAME} ['=' explist1]
    fn localstat(&mut self) -> Result<()> {
        let mut nvars = 0;
        loop {
            let name = self.str_checkname()?;
            self.new_localvar(name, nvars)?;
            nvars += 1;
            if !self.testnext(&Token::Char(b','))? {
                break;
            }
        }
        let mut e = ExpDesc::VOID;
        let nexps = if self.testnext(&Token::Char(b'='))? { self.explist1(&mut e)? } else { 0 };
        self.adjust_assign(nvars, nexps, &mut e)?;
        self.adjustlocalvars(nvars);
        Ok(())
    }

    /// funcname -> NAME {field} [':' NAME]. Gives whether the function needs a `self`.
    fn funcname(&mut self, v: &mut ExpDesc) -> Result<bool> {
        self.singlevar(v)?;
        while self.ls.t == Token::Char(b'.') {
            self.field(v)?;
        }
        if self.ls.t == Token::Char(b':') {
            self.field(v)?;
            return Ok(true);
        }
        Ok(false)
    }

    /// funcstat -> FUNCTION funcname body
    fn funcstat(&mut self, line: i32) -> Result<()> {
        self.next()?; // Skips FUNCTION
        let mut v = ExpDesc::VOID;
        let mut b = ExpDesc::VOID;
        let needself = self.funcname(&mut v)?;
        self.body(&mut b, needself, line)?;
        self.storevar(&v, &mut b)?;
        self.fixline(line); // The definition "happens" in the first line
        Ok(())
    }

    /// stat -> func | assignment
    fn exprstat(&mut self) -> Result<()> {
        let mut v = ExpDesc::VOID;
        self.primaryexp(&mut v)?;
        if v.k == ExpKind::Call {
            self.setcallreturns(&mut v, 0); // The statement uses no results
            Ok(())
        } else {
            self.assignment(v)
        }
    }

    /// stat -> RETURN explist
    fn retstat(&mut self) -> Result<()> {
        self.next()?; // Skips RETURN
        let (mut first, mut nret) = (0, 0); // The registers with the values
        if !self.block_follow() && self.ls.t != Token::Char(b';') {
            let mut e = ExpDesc::VOID;
            nret = self.explist1(&mut e)?;
            if e.k == ExpKind::Call {
                self.setcallreturns(&mut e, LUA_MULTRET);
                if nret == 1 {
                    set_opcode(self.fs.instruction_mut(e.info), OpCode::TailCall);
                }
                first = self.fs.nactvar;
                nret = LUA_MULTRET; // Returns all values
            } else if nret == 1 {
                first = self.exp2anyreg(&mut e)?;
            } else {
                self.exp2nextreg(&mut e)?; // The values must go to the "stack"
                first = self.fs.nactvar;
            }
        }
        self.code_abc(OpCode::Return, first, nret + 1, 0)?;
        Ok(())
    }

    /// stat -> BREAK
    fn breakstat(&mut self) -> Result<()> {
        self.next()?; // Skips BREAK
        let mut upval = false;
        let mut level = self.fs.bl.len();
        while level > 0 && !self.fs.bl[level - 1].isbreakable {
            level -= 1;
            upval |= self.fs.bl[level].upval;
        }
        if level == 0 {
            return Err(self.ls.syntaxerror("no loop to break"));
        }
        if upval {
            self.code_abc(OpCode::Close, self.fs.bl[level - 1].nactvar, 0, 0)?;
        }
        let jump = self.jump()?;
        let breaklist = self.concat(self.fs.bl[level - 1].breaklist, jump)?;
        self.fs.bl[level - 1].breaklist = breaklist;
        Ok(())
    }

    /// Gives whether the statement must be the last of its block.
    fn statement(&mut self) -> Result<bool> {
        let line = self.ls.linenumber; // Messages may need it
        match self.ls.t {
            Token::If => self.ifstat(line)?,
            Token::While => self.whilestat(line)?,
            // stat -> DO block END
            Token::Do => {
                self.next()?;
                self.block()?;
                self.check_match(&Token::End, &Token::Do, line)?;
            }
            Token::For => self.forstat(line)?,
            Token::Repeat => self.repeatstat(line)?,
            Token::Function => self.funcstat(line)?,
            Token::Local => {
                self.next()?;
                if self.testnext(&Token::Function)? {
                    self.localfunc()?;
                } else {
                    self.localstat()?;
                }
            }
            Token::Return => {
                self.retstat()?;
                return Ok(true);
            }
            Token::Break => {
                self.breakstat()?;
                return Ok(true);
            }
            _ => self.exprstat()?,
        }
        Ok(false)
    }

    /// chunk -> { stat [';'] }
    fn chunk(&mut self) -> Result<()> {
        let mut islast = false;
        self.enterlevel()?;
        while !islast && !self.block_follow() {
            islast = self.statement()?;
            self.testnext(&Token::Char(b';'))?;
            self.fs.freereg = self.fs.nactvar; // Frees registers
        }
        self.leavelevel();
        Ok(())
    }
}

/// The priority of unary operators.
const UNARY_PRIORITY: i32 = 8;

/// The longest code of a condition that is moved to the end of its loop.
const MAXEXPWHILE: i32 = 100;

/// The priorities of an operator to its left and right; `^` and `..` are right associative.
fn priority(op: BinOpr) -> (i32, i32) {
    match op {
        BinOpr::Add | BinOpr::Sub => (6, 6),
        BinOpr::Mult | BinOpr::Div => (7, 7),
        BinOpr::Pow => (10, 9),
        BinOpr::Concat => (5, 4),
        BinOpr::Ne | BinOpr::Eq | BinOpr::Lt | BinOpr::Le | BinOpr::Gt | BinOpr::Ge => (3, 3),
        BinOpr::And => (2, 2),
        BinOpr::Or => (1, 1),
    }
}
