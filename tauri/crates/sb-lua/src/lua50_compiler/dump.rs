//! ldump.c: writes a compiled function as bytecode, the way a 64-bit little-endian system does.

use super::code::Constant;
use super::opcodes::{Instruction, FIELD_SIZES};
use super::parser::Proto;
use super::LUA_SIGNATURE;

const VERSION: u8 = 0x50;
const LITTLE_ENDIAN: u8 = 1;

/// Shows readers whether they read numbers right.
const TEST_NUMBER: f64 = 3.141_592_653_589_793_3E7;

// The types of constants
const LUA_TNIL: u8 = 0;
const LUA_TNUMBER: u8 = 3;
const LUA_TSTRING: u8 = 4;

pub(super) fn dump(main: &Proto, source: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    dump_header(&mut out);
    dump_function(&mut out, main, Some(source));
    out
}

fn dump_int(out: &mut Vec<u8>, x: i32) {
    out.extend(x.to_le_bytes());
}

fn dump_count<T>(out: &mut Vec<u8>, items: &[T]) {
    dump_int(out, items.len() as i32);
}

/// A string with a zero at its end, which its size includes.
fn dump_string(out: &mut Vec<u8>, s: &[u8]) {
    out.extend((s.len() as u64 + 1).to_le_bytes());
    out.extend(s);
    out.push(0);
}

/// `source` only for the main function: the others have the same.
fn dump_function(out: &mut Vec<u8>, f: &Proto, source: Option<&[u8]>) {
    match source {
        Some(source) => dump_string(out, source),
        None => out.extend(0u64.to_le_bytes()),
    }
    dump_int(out, f.line_defined);
    out.extend([f.upvalues.len() as u8, f.numparams, f.is_vararg.into(), f.maxstacksize]);
    dump_count(out, &f.lineinfo);
    for &line in &f.lineinfo {
        dump_int(out, line);
    }
    dump_count(out, &f.locvars);
    for local in &f.locvars {
        dump_string(out, &local.varname);
        dump_int(out, local.startpc);
        dump_int(out, local.endpc);
    }
    dump_count(out, &f.upvalues);
    for upvalue in &f.upvalues {
        dump_string(out, upvalue);
    }
    dump_constants(out, f);
    dump_count(out, &f.code);
    for &i in &f.code {
        out.extend(i.to_le_bytes());
    }
}

fn dump_constants(out: &mut Vec<u8>, f: &Proto) {
    dump_count(out, &f.k);
    for constant in &f.k {
        match constant {
            Constant::Nil => out.push(LUA_TNIL),
            Constant::Number(r) => {
                out.push(LUA_TNUMBER);
                out.extend(r.to_le_bytes());
            }
            Constant::String(s) => {
                out.push(LUA_TSTRING);
                dump_string(out, s);
            }
        }
    }
    dump_count(out, &f.p);
    for function in &f.p {
        dump_function(out, function, None);
    }
}

fn dump_header(out: &mut Vec<u8>) {
    out.extend(LUA_SIGNATURE);
    out.extend([VERSION, LITTLE_ENDIAN]);
    // The sizes of int, size_t and an instruction
    out.extend([size_of::<i32>() as u8, size_of::<u64>() as u8, size_of::<Instruction>() as u8]);
    out.extend(FIELD_SIZES);
    out.push(size_of::<f64>() as u8);
    out.extend(TEST_NUMBER.to_le_bytes());
}
