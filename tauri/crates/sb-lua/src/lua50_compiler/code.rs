//! lcode.c: writes the instructions of the function being parsed.

use super::opcodes::*;
use super::parser::{BinOpr, ExpDesc, ExpKind, FuncState, Parser, UnOpr, MAXSTACK};
use super::{CompileError, Result, TString, MAX_INT};

/// The end of a list of jumps: no address, and no link either, since it would link a jump to itself.
pub(super) const NO_JUMP: i32 = -1;

/// A constant, as bytecode holds it.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Constant {
    Nil,
    Number(f64),
    String(TString),
}

/// What finds a constant again (the keys of `h` in C, where the table itself stands for nil).
#[derive(Debug, PartialEq, Eq, Hash)]
pub(super) enum Key {
    Nil,
    /// The bits of the number.
    Number(u64),
    String(TString),
}

impl FuncState {
    /// The instruction at a position, which must be one that `code` gave.
    fn instruction(&self, pc: i32) -> Instruction {
        self.f.code[pc as usize]
    }

    pub fn instruction_mut(&mut self, pc: i32) -> &mut Instruction {
        &mut self.f.code[pc as usize]
    }

    fn addk(&mut self, k: Key, v: Constant) -> Result<i32> {
        if let Some(&index) = self.h.get(&k) {
            return Ok(index);
        }
        let index = self.f.k.len() as i32;
        if index >= MAXARG_BX {
            return Err(CompileError::new("constant table overflow"));
        }
        self.f.k.push(v);
        self.h.insert(k, index);
        Ok(index)
    }

    pub fn string_k(&mut self, s: &TString) -> Result<i32> {
        self.addk(Key::String(s.clone()), Constant::String(s.clone()))
    }

    /// 0 and -0 are the same key, so whichever comes first in a function is used for both. NaN, which Lua refuses as a
    /// key, can't be written in source.
    pub fn number_k(&mut self, r: f64) -> Result<i32> {
        let key = if r == 0.0 { 0.0 } else { r };
        self.addk(Key::Number(key.to_bits()), Constant::Number(r))
    }

    fn nil_constant(&mut self) -> Result<i32> {
        self.addk(Key::Nil, Constant::Nil)
    }
}

impl Parser<'_> {
    pub fn nil(&mut self, from: i32, n: i32) -> Result<()> {
        // No jumps to the current position?
        if self.fs.pc > self.fs.lasttarget {
            let pc = self.fs.pc - 1;
            let previous = self.fs.instruction_mut(pc);
            if has_opcode(*previous, OpCode::LoadNil) {
                let pfrom = getarg_a(*previous);
                let pto = getarg_b(*previous);
                // Can both be one?
                if pfrom <= from && from <= pto + 1 {
                    if from + n - 1 > pto {
                        setarg_b(previous, from + n - 1);
                    }
                    return Ok(());
                }
            }
        }
        self.code_abc(OpCode::LoadNil, from, from + n - 1, 0)?;
        Ok(())
    }

    pub fn jump(&mut self) -> Result<i32> {
        let jpc = std::mem::replace(&mut self.fs.jpc, NO_JUMP); // Saves the list of jumps to here
        let j = self.code_asbx(OpCode::Jmp, 0, NO_JUMP)?;
        self.concat(j, jpc) // Keeps them on hold
    }

    fn condjump(&mut self, op: OpCode, a: i32, b: i32, c: i32) -> Result<i32> {
        self.code_abc(op, a, b, c)?;
        self.jump()
    }

    fn fixjump(&mut self, pc: i32, dest: i32) -> Result<()> {
        let offset = dest - (pc + 1);
        if offset.abs() > MAXARG_SBX {
            return Err(self.ls.syntaxerror("control structure too long"));
        }
        setarg_sbx(self.fs.instruction_mut(pc), offset);
        Ok(())
    }

    /// The current position, marked as the target of a jump, so that nothing is joined with what is before it.
    pub fn getlabel(&mut self) -> i32 {
        self.fs.lasttarget = self.fs.pc;
        self.fs.pc
    }

    fn getjump(&self, pc: i32) -> i32 {
        match getarg_sbx(self.fs.instruction(pc)) {
            NO_JUMP => NO_JUMP, // The end of the list
            offset => pc + 1 + offset,
        }
    }

    /// The position of the test that decides whether the jump is taken, or of the jump itself.
    fn getjumpcontrol(&self, pc: i32) -> i32 {
        if pc >= 1 && is_test(self.fs.instruction(pc - 1)) {
            pc - 1
        } else {
            pc
        }
    }

    /// Whether the list has a jump that doesn't leave a value, or the opposite one.
    fn need_value(&self, mut list: i32, cond: i32) -> bool {
        while list != NO_JUMP {
            let i = self.fs.instruction(self.getjumpcontrol(list));
            if !has_opcode(i, OpCode::Test) || getarg_c(i) != cond {
                return true;
            }
            list = self.getjump(list);
        }
        false
    }

    fn patchlistaux(
        &mut self,
        mut list: i32,
        (ttarget, treg): (i32, i32),
        (ftarget, freg): (i32, i32),
        dtarget: i32,
    ) -> Result<()> {
        while list != NO_JUMP {
            let next = self.getjump(list);
            let control = self.getjumpcontrol(list);
            let i = self.fs.instruction_mut(control);
            let target = if !has_opcode(*i, OpCode::Test) {
                dtarget
            } else {
                let (target, reg) = if getarg_c(*i) != 0 { (ttarget, treg) } else { (ftarget, freg) };
                let reg = if reg == NO_REG { getarg_b(*i) } else { reg };
                setarg_a(i, reg);
                target
            };
            self.fixjump(list, target)?;
            list = next;
        }
        Ok(())
    }

    fn dischargejpc(&mut self) -> Result<()> {
        let pc = self.fs.pc;
        self.patchlistaux(self.fs.jpc, (pc, NO_REG), (pc, NO_REG), pc)?;
        self.fs.jpc = NO_JUMP;
        Ok(())
    }

    pub fn patchlist(&mut self, list: i32, target: i32) -> Result<()> {
        if target == self.fs.pc {
            self.patchtohere(list)
        } else {
            self.patchlistaux(list, (target, NO_REG), (target, NO_REG), target)
        }
    }

    pub fn patchtohere(&mut self, list: i32) -> Result<()> {
        self.getlabel();
        self.fs.jpc = self.concat(self.fs.jpc, list)?;
        Ok(())
    }

    /// The jump that is known to be the furthest in a list.
    fn known_tail(&self, list: i32) -> i32 {
        match self.fs.tails[list as usize] {
            NO_JUMP => list,
            tail => tail,
        }
    }

    /// Adds the jumps of the second list to the first, and gives the list of both.
    ///
    /// Lua walks through the first list to find its end each time, which takes half a minute for 100,000 jumps to one
    /// place, and four times as long for twice as many. `tails` remembers where that end is, or a jump near it.
    pub fn concat(&mut self, l1: i32, l2: i32) -> Result<i32> {
        if l2 == NO_JUMP {
            return Ok(l1);
        }
        if l1 == NO_JUMP {
            return Ok(l2);
        }
        let mut list = self.known_tail(l1);
        loop {
            match self.getjump(list) {
                NO_JUMP => break,
                next => list = next,
            }
        }
        self.fixjump(list, l2)?;
        self.fs.tails[l1 as usize] = self.known_tail(l2);
        Ok(l1)
    }

    pub fn checkstack(&mut self, n: i32) -> Result<()> {
        let newstack = self.fs.freereg.saturating_add(n);
        if newstack > i32::from(self.fs.f.maxstacksize) {
            if newstack >= MAXSTACK {
                return Err(self.ls.syntaxerror("function or expression too complex"));
            }
            self.fs.f.maxstacksize = newstack as u8;
        }
        Ok(())
    }

    pub fn reserveregs(&mut self, n: i32) -> Result<()> {
        self.checkstack(n)?;
        self.fs.freereg += n;
        Ok(())
    }

    fn freereg(&mut self, reg: i32) {
        if reg >= self.fs.nactvar && reg < MAXSTACK {
            self.fs.freereg -= 1;
        }
    }

    fn freeexp(&mut self, e: &ExpDesc) {
        if e.k == ExpKind::NonReloc {
            self.freereg(e.info);
        }
    }

    pub fn setcallreturns(&mut self, e: &mut ExpDesc, nresults: i32) {
        // An open function call?
        if e.k == ExpKind::Call {
            let call = self.fs.instruction_mut(e.info);
            setarg_c(call, nresults + 1);
            // A regular expression?
            if nresults == 1 {
                e.k = ExpKind::NonReloc;
                e.info = getarg_a(*call);
            }
        }
    }

    pub fn dischargevars(&mut self, e: &mut ExpDesc) -> Result<()> {
        match e.k {
            ExpKind::Local => e.k = ExpKind::NonReloc,
            ExpKind::Upval => {
                e.info = self.code_abc(OpCode::GetUpval, 0, e.info, 0)?;
                e.k = ExpKind::Relocable;
            }
            ExpKind::Global => {
                e.info = self.code_abx(OpCode::GetGlobal, 0, e.info)?;
                e.k = ExpKind::Relocable;
            }
            ExpKind::Indexed => {
                self.freereg(e.aux);
                self.freereg(e.info);
                e.info = self.code_abc(OpCode::GetTable, 0, e.info, e.aux)?;
                e.k = ExpKind::Relocable;
            }
            ExpKind::Call => self.setcallreturns(e, 1),
            _ => {} // There is a value already, somewhere
        }
        Ok(())
    }

    fn code_label(&mut self, a: i32, b: i32, jump: i32) -> Result<i32> {
        self.getlabel(); // These instructions may be the targets of jumps
        self.code_abc(OpCode::LoadBool, a, b, jump)
    }

    fn discharge2reg(&mut self, e: &mut ExpDesc, reg: i32) -> Result<()> {
        self.dischargevars(e)?;
        match e.k {
            ExpKind::Nil => self.nil(reg, 1)?,
            ExpKind::False | ExpKind::True => {
                self.code_abc(OpCode::LoadBool, reg, i32::from(e.k == ExpKind::True), 0)?;
            }
            ExpKind::K => {
                self.code_abx(OpCode::LoadK, reg, e.info)?;
            }
            ExpKind::Relocable => setarg_a(self.fs.instruction_mut(e.info), reg),
            ExpKind::NonReloc => {
                if reg != e.info {
                    self.code_abc(OpCode::Move, reg, e.info, 0)?;
                }
            }
            _ => return Ok(()), // Void or Jmp: nothing to do
        }
        e.info = reg;
        e.k = ExpKind::NonReloc;
        Ok(())
    }

    fn discharge2anyreg(&mut self, e: &mut ExpDesc) -> Result<()> {
        if e.k != ExpKind::NonReloc {
            self.reserveregs(1)?;
            self.discharge2reg(e, self.fs.freereg - 1)?;
        }
        Ok(())
    }

    fn exp2reg(&mut self, e: &mut ExpDesc, reg: i32) -> Result<()> {
        self.discharge2reg(e, reg)?;
        if e.k == ExpKind::Jmp {
            e.t = self.concat(e.t, e.info)?; // Puts this jump in the `t` list
        }
        if e.hasjumps() {
            let mut p_f = NO_JUMP; // Position of a possible load of false
            let mut p_t = NO_JUMP; // Position of a possible load of true
            if self.need_value(e.t, 1) || self.need_value(e.f, 0) {
                // The first jump, over the loads
                let fj = if e.k == ExpKind::Jmp { NO_JUMP } else { self.jump()? };
                p_f = self.code_label(reg, 0, 1)?;
                p_t = self.code_label(reg, 1, 0)?;
                self.patchtohere(fj)?;
            }
            let end = self.getlabel(); // Position after the whole expression
            self.patchlistaux(e.f, (p_f, NO_REG), (end, reg), p_f)?;
            self.patchlistaux(e.t, (end, reg), (p_t, NO_REG), p_t)?;
        }
        e.f = NO_JUMP;
        e.t = NO_JUMP;
        e.info = reg;
        e.k = ExpKind::NonReloc;
        Ok(())
    }

    pub fn exp2nextreg(&mut self, e: &mut ExpDesc) -> Result<()> {
        self.dischargevars(e)?;
        self.freeexp(e);
        self.reserveregs(1)?;
        self.exp2reg(e, self.fs.freereg - 1)
    }

    pub fn exp2anyreg(&mut self, e: &mut ExpDesc) -> Result<i32> {
        self.dischargevars(e)?;
        if e.k == ExpKind::NonReloc {
            if !e.hasjumps() {
                return Ok(e.info); // Is in a register already
            }
            // The register isn't a local's?
            if e.info >= self.fs.nactvar {
                self.exp2reg(e, e.info)?;
                return Ok(e.info);
            }
        }
        self.exp2nextreg(e)?;
        Ok(e.info)
    }

    pub fn exp2val(&mut self, e: &mut ExpDesc) -> Result<()> {
        if e.hasjumps() {
            self.exp2anyreg(e)?;
            Ok(())
        } else {
            self.dischargevars(e)
        }
    }

    /// A register, or a constant if its number is small enough.
    pub fn exp2rk(&mut self, e: &mut ExpDesc) -> Result<i32> {
        self.exp2val(e)?;
        match e.k {
            ExpKind::Nil if self.fs.f.k.len() as i32 + MAXSTACK <= MAXARG_C => {
                e.info = self.fs.nil_constant()?;
                e.k = ExpKind::K;
                Ok(e.info + MAXSTACK)
            }
            ExpKind::K if e.info + MAXSTACK <= MAXARG_C => Ok(e.info + MAXSTACK),
            _ => self.exp2anyreg(e),
        }
    }

    pub fn storevar(&mut self, var: &ExpDesc, exp: &mut ExpDesc) -> Result<()> {
        match var.k {
            ExpKind::Local => {
                self.freeexp(exp);
                return self.exp2reg(exp, var.info);
            }
            ExpKind::Upval => {
                let e = self.exp2anyreg(exp)?;
                self.code_abc(OpCode::SetUpval, e, var.info, 0)?;
            }
            ExpKind::Global => {
                let e = self.exp2anyreg(exp)?;
                self.code_abx(OpCode::SetGlobal, e, var.info)?;
            }
            ExpKind::Indexed => {
                let e = self.exp2rk(exp)?;
                self.code_abc(OpCode::SetTable, var.info, var.aux, e)?;
            }
            _ => {} // Nothing else gets here
        }
        self.freeexp(exp);
        Ok(())
    }

    pub fn self_op(&mut self, e: &mut ExpDesc, key: &mut ExpDesc) -> Result<()> {
        self.exp2anyreg(e)?;
        self.freeexp(e);
        let func = self.fs.freereg;
        self.reserveregs(2)?;
        let key_rk = self.exp2rk(key)?;
        self.code_abc(OpCode::SelfOp, func, e.info, key_rk)?;
        self.freeexp(key);
        e.info = func;
        e.k = ExpKind::NonReloc;
        Ok(())
    }

    fn invertjump(&mut self, e: &ExpDesc) {
        let control = self.getjumpcontrol(e.info);
        let i = self.fs.instruction_mut(control);
        setarg_a(i, i32::from(getarg_a(*i) == 0));
    }

    fn jumponcond(&mut self, e: &mut ExpDesc, cond: bool) -> Result<i32> {
        if e.k == ExpKind::Relocable {
            let ie = self.fs.instruction(e.info);
            if has_opcode(ie, OpCode::Not) {
                self.fs.pc -= 1; // Removes the `Not` before
                return self.condjump(OpCode::Test, NO_REG, getarg_b(ie), i32::from(!cond));
            }
        }
        self.discharge2anyreg(e)?;
        self.freeexp(e);
        self.condjump(OpCode::Test, NO_REG, e.info, i32::from(cond))
    }

    pub fn goiftrue(&mut self, e: &mut ExpDesc) -> Result<()> {
        self.dischargevars(e)?;
        // The position of the last jump
        let pc = match e.k {
            ExpKind::K | ExpKind::True => NO_JUMP, // Always true
            ExpKind::False => self.jump()?,
            ExpKind::Jmp => {
                self.invertjump(e);
                e.info
            }
            _ => self.jumponcond(e, false)?,
        };
        e.f = self.concat(e.f, pc)?;
        Ok(())
    }

    pub fn goiffalse(&mut self, e: &mut ExpDesc) -> Result<()> {
        self.dischargevars(e)?;
        let pc = match e.k {
            ExpKind::Nil | ExpKind::False => NO_JUMP, // Always false
            ExpKind::True => self.jump()?,
            ExpKind::Jmp => e.info,
            _ => self.jumponcond(e, true)?,
        };
        e.t = self.concat(e.t, pc)?;
        Ok(())
    }

    fn codenot(&mut self, e: &mut ExpDesc) -> Result<()> {
        self.dischargevars(e)?;
        match e.k {
            ExpKind::Nil | ExpKind::False => e.k = ExpKind::True,
            ExpKind::K | ExpKind::True => e.k = ExpKind::False,
            ExpKind::Jmp => self.invertjump(e),
            ExpKind::Relocable | ExpKind::NonReloc => {
                self.discharge2anyreg(e)?;
                self.freeexp(e);
                e.info = self.code_abc(OpCode::Not, 0, e.info, 0)?;
                e.k = ExpKind::Relocable;
            }
            _ => {} // Nothing else gets here
        }
        std::mem::swap(&mut e.f, &mut e.t);
        Ok(())
    }

    pub fn indexed(&mut self, t: &mut ExpDesc, k: &mut ExpDesc) -> Result<()> {
        t.aux = self.exp2rk(k)?;
        t.k = ExpKind::Indexed;
        Ok(())
    }

    pub fn prefix(&mut self, op: UnOpr, e: &mut ExpDesc) -> Result<()> {
        match op {
            UnOpr::Minus => {
                self.exp2val(e)?;
                if e.k == ExpKind::K {
                    if let Some(&Constant::Number(r)) = self.fs.f.k.get(e.info as usize) {
                        e.info = self.fs.number_k(-r)?;
                        return Ok(());
                    }
                }
                self.exp2anyreg(e)?;
                self.freeexp(e);
                e.info = self.code_abc(OpCode::Unm, 0, e.info, 0)?;
                e.k = ExpKind::Relocable;
                Ok(())
            }
            UnOpr::Not => self.codenot(e),
        }
    }

    pub fn infix(&mut self, op: BinOpr, v: &mut ExpDesc) -> Result<()> {
        match op {
            BinOpr::And => {
                self.goiftrue(v)?;
                self.patchtohere(v.t)?;
                v.t = NO_JUMP;
            }
            BinOpr::Or => {
                self.goiffalse(v)?;
                self.patchtohere(v.f)?;
                v.f = NO_JUMP;
            }
            BinOpr::Concat => self.exp2nextreg(v)?, // The operand must be on the "stack"
            _ => {
                self.exp2rk(v)?;
            }
        }
        Ok(())
    }

    fn codebinop(&mut self, res: &mut ExpDesc, op: BinOpr, o1: i32, o2: i32) -> Result<()> {
        let arithmetic = match op {
            BinOpr::Add => Some(OpCode::Add),
            BinOpr::Sub => Some(OpCode::Sub),
            BinOpr::Mult => Some(OpCode::Mul),
            BinOpr::Div => Some(OpCode::Div),
            BinOpr::Pow => Some(OpCode::Pow),
            _ => None,
        };
        if let Some(opc) = arithmetic {
            res.info = self.code_abc(opc, 0, o1, o2)?;
            res.k = ExpKind::Relocable;
            return Ok(());
        }
        // Greater is less with the operands exchanged
        res.info = match op {
            BinOpr::Ne => self.condjump(OpCode::Eq, 0, o1, o2)?,
            BinOpr::Lt => self.condjump(OpCode::Lt, 1, o1, o2)?,
            BinOpr::Le => self.condjump(OpCode::Le, 1, o1, o2)?,
            BinOpr::Gt => self.condjump(OpCode::Lt, 1, o2, o1)?,
            BinOpr::Ge => self.condjump(OpCode::Le, 1, o2, o1)?,
            _ => self.condjump(OpCode::Eq, 1, o1, o2)?,
        };
        res.k = ExpKind::Jmp;
        Ok(())
    }

    pub fn posfix(&mut self, op: BinOpr, e1: &mut ExpDesc, e2: &mut ExpDesc) -> Result<()> {
        match op {
            BinOpr::And => {
                self.dischargevars(e2)?;
                let f = self.concat(e1.f, e2.f)?;
                *e1 = ExpDesc { f, ..*e2 };
            }
            BinOpr::Or => {
                self.dischargevars(e2)?;
                let t = self.concat(e1.t, e2.t)?;
                *e1 = ExpDesc { t, ..*e2 };
            }
            BinOpr::Concat => {
                self.exp2val(e2)?;
                if e2.k == ExpKind::Relocable && has_opcode(self.fs.instruction(e2.info), OpCode::Concat) {
                    self.freeexp(e1);
                    setarg_b(self.fs.instruction_mut(e2.info), e1.info);
                    e1.k = e2.k;
                    e1.info = e2.info;
                } else {
                    self.exp2nextreg(e2)?;
                    self.freeexp(e2);
                    self.freeexp(e1);
                    e1.info = self.code_abc(OpCode::Concat, 0, e1.info, e2.info)?;
                    e1.k = ExpKind::Relocable;
                }
            }
            _ => {
                let o1 = self.exp2rk(e1)?;
                let o2 = self.exp2rk(e2)?;
                self.freeexp(e2);
                self.freeexp(e1);
                self.codebinop(e1, op, o1, o2)?;
            }
        }
        Ok(())
    }

    pub fn fixline(&mut self, line: i32) {
        if let Some(last) = self.fs.f.lineinfo.get_mut((self.fs.pc - 1) as usize) {
            *last = line;
        }
    }

    pub fn code(&mut self, i: Instruction, line: i32) -> Result<i32> {
        self.dischargejpc()?; // `pc` will change
        let fs = &mut *self.fs;
        if fs.pc >= MAX_INT {
            return Err(CompileError::new("code size overflow"));
        }
        // What was at `pc` is gone if it was moved back
        fs.f.code.truncate(fs.pc as usize);
        fs.f.code.push(i);
        fs.f.lineinfo.truncate(fs.pc as usize);
        fs.f.lineinfo.push(line);
        fs.tails.truncate(fs.pc as usize);
        fs.tails.push(NO_JUMP);
        fs.pc += 1;
        Ok(fs.pc - 1)
    }

    pub fn code_abc(&mut self, o: OpCode, a: i32, b: i32, c: i32) -> Result<i32> {
        self.code(create_abc(o, a, b, c), self.ls.lastline)
    }

    pub fn code_abx(&mut self, o: OpCode, a: i32, bx: i32) -> Result<i32> {
        self.code(create_abx(o, a, bx), self.ls.lastline)
    }

    pub fn code_asbx(&mut self, o: OpCode, a: i32, sbx: i32) -> Result<i32> {
        self.code_abx(o, a, sbx + MAXARG_SBX)
    }
}
