//! Shared parts of the check's tools: random numbers, bytecode files, result packs of the C# oracle
use sb_lua::luadec_core::{decompile_lua_function, DecompilationOptions, LuaFile, LuaVersion};
use sb_lua::luadec_passes::Lua50Decompiler;

pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E3779B97F4A7C15) ^ 0xD1B54A32D192ED03)
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ z >> 27).wrapping_mul(0x94D049BB133111EB);
        z ^ z >> 31
    }
    /// 0..n
    pub fn n(&mut self, n: usize) -> usize {
        (self.next() >> 16) as usize % n.max(1)
    }
    pub fn p(&mut self, percent: usize) -> bool {
        self.n(100) < percent
    }
    pub fn of<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.n(items.len())]
    }
}

pub type Bytes = Vec<u8>;

#[derive(Clone, Default, Debug)]
pub struct Func {
    pub source: Bytes,
    pub line: u32,
    pub ups: u8,
    pub params: u8,
    pub vararg: u8,
    pub stack: u8,
    pub lines: Vec<u32>,
    pub locals: Vec<(Bytes, u32, u32)>,
    pub up_names: Vec<Bytes>,
    pub constants: Vec<K>,
    pub children: Vec<Func>,
    pub code: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum K {
    Nil,
    Num(u64),
    Str(Bytes),
    Raw(Bytes),
}

struct Cursor<'a>(&'a [u8]);
impl Cursor<'_> {
    fn take(&mut self, n: usize) -> &[u8] {
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        a
    }
    fn u8(&mut self) -> u8 {
        self.take(1)[0]
    }
    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.take(4).try_into().unwrap())
    }
    fn u64(&mut self) -> u64 {
        u64::from_le_bytes(self.take(8).try_into().unwrap())
    }
    /// With the terminating zero; empty for none
    fn text(&mut self) -> Bytes {
        let n = self.u64() as usize;
        self.take(n).to_vec()
    }
    fn many<T>(&mut self, mut f: impl FnMut(&mut Self) -> T) -> Vec<T> {
        (0..self.u32()).map(|_| f(self)).collect()
    }
    fn func(&mut self) -> Func {
        Func {
            source: self.text(),
            line: self.u32(),
            ups: self.u8(),
            params: self.u8(),
            vararg: self.u8(),
            stack: self.u8(),
            lines: self.many(Self::u32),
            locals: self.many(|c| (c.text(), c.u32(), c.u32())),
            up_names: self.many(Self::text),
            constants: self.many(|c| match c.u8() {
                3 => K::Num(c.u64()),
                4 => K::Str(c.text()),
                0 => K::Nil,
                t => panic!("constant {t}"),
            }),
            children: self.many(Self::func),
            code: self.many(Self::u32),
        }
    }
}

pub const HEADER: [u8; 22] = [
    0x1B, b'L', b'u', b'a', 0x50, 1, 4, 8, 4, 6, 8, 9, 9, 8, 0xB6, 0x09, 0x93, 0x68, 0xE7, 0xF5, 0x7D, 0x41,
];

pub fn parse(data: &[u8]) -> Func {
    assert_eq!(data[..14], HEADER[..14]);
    let mut c = Cursor(&data[22..]);
    let f = c.func();
    assert!(c.0.is_empty());
    f
}

pub fn emit(f: &Func) -> Bytes {
    let mut out = HEADER.to_vec();
    emit_func(f, &mut out);
    out
}

fn emit_func(f: &Func, out: &mut Bytes) {
    fn n(out: &mut Bytes, n: usize) {
        out.extend((n as u32).to_le_bytes());
    }
    fn text(out: &mut Bytes, t: &[u8]) {
        out.extend((t.len() as u64).to_le_bytes());
        out.extend(t);
    }
    text(out, &f.source);
    n(out, f.line as usize);
    out.extend([f.ups, f.params, f.vararg, f.stack]);
    n(out, f.lines.len());
    f.lines.iter().for_each(|&l| n(out, l as usize));
    n(out, f.locals.len());
    for (name, a, b) in &f.locals {
        text(out, name);
        n(out, *a as usize);
        n(out, *b as usize);
    }
    n(out, f.up_names.len());
    f.up_names.iter().for_each(|u| text(out, u));
    n(out, f.constants.len());
    for k in &f.constants {
        match k {
            K::Nil => out.push(0),
            K::Num(v) => {
                out.push(3);
                out.extend(v.to_le_bytes());
            }
            K::Str(s) => {
                out.push(4);
                text(out, s);
            }
            K::Raw(b) => out.extend(b),
        }
    }
    n(out, f.children.len());
    f.children.iter().for_each(|c| emit_func(c, out));
    n(out, f.code.len());
    f.code.iter().for_each(|&c| n(out, c as usize));
}

impl Func {
    /// Calls f for this function and all within it.
    pub fn each(&mut self, f: &mut impl FnMut(&mut Func)) {
        f(self);
        self.children.iter_mut().for_each(|c| c.each(f));
    }
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(Func::count).sum::<usize>()
    }
    pub fn nth(&mut self, n: &mut usize) -> Option<&mut Func> {
        if *n == 0 {
            return Some(self);
        }
        *n -= 1;
        self.children.iter_mut().find_map(|c| c.nth(n))
    }
    pub fn strip(&mut self) {
        self.each(&mut |f| {
            f.source.clear();
            f.lines.clear();
            f.locals.clear();
            f.up_names.clear();
        });
    }
}

// Instructions
pub const OPS: [&str; 35] = [
    "MOVE", "LOADK", "LOADBOOL", "LOADNIL", "GETUPVAL", "GETGLOBAL", "GETTABLE", "SETGLOBAL", "SETUPVAL", "SETTABLE",
    "NEWTABLE", "SELF", "ADD", "SUB", "MUL", "DIV", "POW", "UNM", "NOT", "CONCAT", "JMP", "EQ", "LT", "LE", "TEST",
    "CALL", "TAILCALL", "RETURN", "FORLOOP", "TFORLOOP", "TFORPREP", "SETLIST", "SETLISTO", "CLOSE", "CLOSURE",
];
pub fn op(i: u32) -> u32 {
    i & 63
}
pub fn a(i: u32) -> u32 {
    i >> 24
}
pub fn b(i: u32) -> u32 {
    i >> 15 & 511
}
pub fn c(i: u32) -> u32 {
    i >> 6 & 511
}
pub fn bx(i: u32) -> u32 {
    i >> 6 & 0x3FFFF
}
pub fn sbx(i: u32) -> i32 {
    bx(i) as i32 - 131071
}
pub fn abc(op: u32, a: u32, b: u32, c: u32) -> u32 {
    a << 24 | (b & 511) << 15 | (c & 511) << 6 | op
}
pub fn abx(op: u32, a: u32, bx: u32) -> u32 {
    a << 24 | (bx & 0x3FFFF) << 6 | op
}
pub fn asbx(op: u32, a: u32, sbx: i32) -> u32 {
    abx(op, a, (sbx + 131071) as u32)
}
pub fn is_jump(i: u32) -> bool {
    matches!(op(i), 20 | 28 | 30)
}

pub fn listing(f: &Func, depth: usize) -> String {
    let pad = "  ".repeat(depth);
    let mut s = format!("{pad}function: {} params, {} ups, vararg {}, stack {}\n", f.params, f.ups, f.vararg, f.stack);
    for (i, k) in f.constants.iter().enumerate() {
        let k = match k {
            K::Num(n) => f64::from_bits(*n).to_string(),
            K::Str(t) => format!("{:?}", String::from_utf8_lossy(t)),
            k => format!("{k:?}"),
        };
        s += &format!("{pad}  K{i} = {k}\n");
    }
    for (name, a, b) in &f.locals {
        s += &format!("{pad}  local {} {a}..{b}\n", String::from_utf8_lossy(name).trim_end_matches('\0'));
    }
    for (n, &i) in f.code.iter().enumerate() {
        let name = OPS.get(op(i) as usize).copied().unwrap_or("?");
        s += &match op(i) {
            20 | 28 | 30 => format!("{pad}  {n}: {name} {} -> {}\n", a(i), n as i32 + 1 + sbx(i)),
            1 | 5 | 7 | 31 | 32 | 34 => format!("{pad}  {n}: {name} {} {}\n", a(i), bx(i)),
            _ => format!("{pad}  {n}: {name} {} {} {}\n", a(i), b(i), c(i)),
        };
    }
    f.children.iter().for_each(|c| s += &listing(c, depth + 1));
    s
}

// Results

pub struct Outcome {
    pub kind: char,
    pub text: String,
    pub irs: Vec<(String, String)>,
}

pub fn rust(data: &[u8], ir: bool) -> Outcome {
    let file = match LuaFile::read(data) {
        Ok(file) => file,
        Err(e) => return Outcome { kind: 'R', text: e.to_string(), irs: vec![] },
    };
    if file.version() != LuaVersion::Lua50 {
        return Outcome { kind: 'V', text: format!("{:?}", file.version()), irs: vec![] };
    }
    match decompile_lua_function(DecompilationOptions { dump_ir_passes: ir }, &Lua50Decompiler, &file) {
        Err(e) => Outcome { kind: 'X', text: e.to_string(), irs: vec![] },
        Ok(r) => {
            let irs = r.ir_results.into_iter().map(|r| (r.pass, r.ir)).collect();
            match r.source {
                Ok(t) => Outcome { kind: 'T', text: t.replace("\r\n", "\n"), irs },
                Err(e) => Outcome { kind: 'E', text: e, irs },
            }
        }
    }
}

/// Reads a pack entry by entry, since they can be larger than the memory
pub fn pack(path: &str) -> impl Iterator<Item = (String, Outcome)> {
    use std::io::Read;
    let mut r = std::io::BufReader::with_capacity(1 << 20, std::fs::File::open(path).unwrap());
    fn int(r: &mut impl Read) -> Option<usize> {
        let mut b = [0; 4];
        r.read_exact(&mut b).ok()?;
        Some(u32::from_le_bytes(b) as usize)
    }
    fn text(r: &mut impl Read) -> Option<String> {
        let n = int(r)?;
        let mut b = vec![0; n];
        r.read_exact(&mut b).ok()?;
        Some(String::from_utf8(b).unwrap())
    }
    std::iter::from_fn(move || {
        let name = text(&mut r)?;
        let mut k = [0];
        r.read_exact(&mut k).ok()?;
        let source = text(&mut r)?;
        let n = int(&mut r)?;
        let irs = (0..n).map(|_| Some((text(&mut r)?, text(&mut r)?))).collect::<Option<_>>()?;
        Some((name, Outcome { kind: k[0] as char, text: source, irs }))
    })
}
