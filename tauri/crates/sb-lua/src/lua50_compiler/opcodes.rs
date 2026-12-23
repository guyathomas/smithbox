//! lopcodes.h: how an instruction is put together. From the low bits: the opcode (6), C (9), B (9) and A (8); B and C
//! are also one number, Bx, which jumps use with `MAXARG_SBX` for zero.

pub(super) type Instruction = u32;

const SIZE_OP: u32 = 6;
const SIZE_C: u32 = 9;
const SIZE_B: u32 = 9;
const SIZE_BX: u32 = SIZE_C + SIZE_B;
const SIZE_A: u32 = 8;

const POS_C: u32 = SIZE_OP;
const POS_B: u32 = POS_C + SIZE_C;
const POS_BX: u32 = POS_C;
const POS_A: u32 = POS_B + SIZE_B;

pub(super) const MAXARG_BX: i32 = (1 << SIZE_BX) - 1;
pub(super) const MAXARG_SBX: i32 = MAXARG_BX >> 1;
pub(super) const MAXARG_A: i32 = (1 << SIZE_A) - 1;
pub(super) const MAXARG_C: i32 = (1 << SIZE_C) - 1;

/// The sizes the header of the bytecode gives: opcode, A, B and C.
pub(super) const FIELD_SIZES: [u8; 4] = [SIZE_OP as u8, SIZE_A as u8, SIZE_B as u8, SIZE_C as u8];

/// No register, but fits in A.
pub(super) const NO_REG: i32 = MAXARG_A;

/// How many items of a table constructor go into one `SetList`.
pub(super) const LFIELDS_PER_FLUSH: i32 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub(super) enum OpCode {
    Move,
    LoadK,
    LoadBool,
    LoadNil,
    GetUpval,
    GetGlobal,
    GetTable,
    SetGlobal,
    SetUpval,
    SetTable,
    NewTable,
    SelfOp,
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Unm,
    Not,
    Concat,
    Jmp,
    Eq,
    Lt,
    Le,
    Test,
    Call,
    TailCall,
    Return,
    ForLoop,
    TForLoop,
    TForPrep,
    SetList,
    SetListO,
    Close,
    Closure,
}

const fn mask(size: u32, position: u32) -> Instruction {
    ((1 << size) - 1) << position
}

fn get(i: Instruction, size: u32, position: u32) -> i32 {
    (i >> position & mask(size, 0)) as i32
}

fn set(i: &mut Instruction, value: i32, size: u32, position: u32) {
    *i = *i & !mask(size, position) | (value as u32) << position & mask(size, position);
}

pub(super) fn has_opcode(i: Instruction, op: OpCode) -> bool {
    i & mask(SIZE_OP, 0) == op as u32
}

pub(super) fn set_opcode(i: &mut Instruction, op: OpCode) {
    set(i, op as i32, SIZE_OP, 0);
}

/// Whether the instruction decides if the next one, a jump, is skipped (`OpModeT`).
pub(super) fn is_test(i: Instruction) -> bool {
    use OpCode::*;
    [Eq, Lt, Le, Test, TForLoop].iter().any(|&op| has_opcode(i, op))
}

pub(super) fn getarg_a(i: Instruction) -> i32 {
    get(i, SIZE_A, POS_A)
}

pub(super) fn setarg_a(i: &mut Instruction, a: i32) {
    set(i, a, SIZE_A, POS_A);
}

pub(super) fn getarg_b(i: Instruction) -> i32 {
    get(i, SIZE_B, POS_B)
}

pub(super) fn setarg_b(i: &mut Instruction, b: i32) {
    set(i, b, SIZE_B, POS_B);
}

pub(super) fn getarg_c(i: Instruction) -> i32 {
    get(i, SIZE_C, POS_C)
}

pub(super) fn setarg_c(i: &mut Instruction, c: i32) {
    set(i, c, SIZE_C, POS_C);
}

pub(super) fn getarg_sbx(i: Instruction) -> i32 {
    get(i, SIZE_BX, POS_BX) - MAXARG_SBX
}

pub(super) fn setarg_sbx(i: &mut Instruction, sbx: i32) {
    set(i, sbx + MAXARG_SBX, SIZE_BX, POS_BX);
}

/// Doesn't cut values that are too large, as in C.
pub(super) fn create_abc(op: OpCode, a: i32, b: i32, c: i32) -> Instruction {
    op as u32 | (a as u32) << POS_A | (b as u32) << POS_B | (c as u32) << POS_C
}

pub(super) fn create_abx(op: OpCode, a: i32, bx: i32) -> Instruction {
    op as u32 | (a as u32) << POS_A | (bx as u32) << POS_BX
}
