// gen <out dir> <count> <seed>: structured Havok Script functions written straight as instructions (no Lua source, no
// compiler), with debug information that sits anywhere, DATA after anything, and all kinds of constants
use tools::bytecode::*;
use tools::rng::Rng;

struct F {
    code: Vec<u32>,
    consts: Vec<Vec<u8>>,
    /// registers that hold something
    live: u32,
    limit: u32,
    ups: usize,
    children: Vec<Proto>,
    locals: Vec<Vec<u8>>,
    /// (loop's break jumps) to patch
    breaks: Vec<Vec<usize>>,
    debug: usize,
    data: usize,
    odd: usize,
    wide: bool,
    depth: usize,
    vararg: bool,
    mild: bool,
}

fn number(n: f64, wide: bool) -> Vec<u8> {
    let mut c = vec![3];
    if wide { c.extend(n.to_be_bytes()) } else { c.extend((n as f32).to_be_bytes()) }
    c
}

impl F {
    fn new(r: &mut Rng, parameters: u32, ups: usize, debug: usize, wide: bool, depth: usize) -> Self {
        let mut consts: Vec<Vec<u8>> = Vec::new();
        let names = ["env", "act", "hkbSelf", "x y", "end", "日本語", "f", "g", "ab_1", "State", "", "a\"b", "l\nm", "self", "Fire"];
        let numbers = [0.0, 1.0, -1.0, 0.1, 1e15, 1e16, 1e-5, 123456.789, -0.0, f64::INFINITY, f64::NAN, 16777216.0, 3.4e38, 2147483648.0];
        for _ in 0..4 + r.below(14) {
            let c = match r.below(20) {
                0..=10 => string(r.pick(&names)),
                11..=15 => number(r.pick(&numbers), wide),
                16 => vec![1, 0],
                17 => vec![1, 1],
                18 => vec![0],
                _ => {
                    if r.chance(50) { vec![4, 0, 0, 0, 0, 0, 0, 0, 0] } else {
                        let mut c = vec![4, 0, 0, 0, 0, 0, 0, 0, 5];
                        c.extend([0xE3, 0x81, b'(', 0xFF, 0]);
                        c
                    }
                }
            };
            consts.push(c);
        }
        if r.chance(3) {
            for i in 0..300 { consts.push(string(&format!("k{i}"))) }
        }
        F {
            code: vec![], consts, live: parameters, limit: 0, ups, children: vec![], locals: vec![], breaks: vec![],
            debug, data: [0, 0, 15, 50][r.below(4)], odd: [0, 0, 2, 8][r.below(4)], wide, depth, vararg: r.chance(15), mild: r.chance(80),
        }
    }
    fn k(&self, r: &mut Rng) -> u32 { r.below(self.consts.len().min(256)) as u32 }
    fn s(&self, r: &mut Rng) -> u32 {
        // Mostly a string
        for _ in 0..6 {
            let k = self.k(r);
            if self.consts[k as usize][0] == 4 { return k }
        }
        self.k(r)
    }
    fn kx(&self, r: &mut Rng) -> u32 { r.below(self.consts.len()) as u32 }
    fn reg(&self, r: &mut Rng) -> u32 {
        if self.odd > 0 && r.chance(self.odd) { return r.below(self.live as usize + 4) as u32 }
        r.below(self.live.max(1) as usize) as u32
    }
    /// The operand C
    fn rk(&self, r: &mut Rng) -> u32 { if r.chance(50) { 0x100 | self.k(r) } else { self.reg(r) } }
    fn new_reg(&mut self, r: &mut Rng) -> u32 {
        if self.live < 60 && r.chance(60) || self.live == 0 { self.live += 1; self.live - 1 } else { self.reg(r) }
    }
    fn put(&mut self, r: &mut Rng, x: u32) {
        self.code.push(x);
        self.limit = self.limit.max(self.live);
        if r.chance(self.data) {
            for _ in 0..1 + r.below(3) { self.code.push(abx(76, r.below(3) as u32, r.below(70000) as u32)) }
        }
        if r.chance(self.debug) {
            // A local that starts after this instruction, or near it
            let at = (self.code.len() + [0, 0, 0, 1, 2][r.below(5)]) as u32 - if r.chance(10) { 1 } else { 0 };
            for _ in 0..1 + r.below(8) / 5 {
                let names = ["a", "b", "(for index)", "i", "k", "v", "x y", "self", "ローカル", "a", ""];
                let mut l = string(r.pick(&names))[1..].to_vec();
                if r.chance(3) { l = vec![0; 8] }
                l.extend(at.to_be_bytes());
                l.extend((at + r.below(20) as u32).to_be_bytes());
                self.locals.push(l);
            }
        }
    }
    /// A condition: the instruction and the jump that is taken when it doesn't hold. Returns the jump's place.
    fn condition(&mut self, r: &mut Rng) -> usize {
        let a = r.below(2) as u32;
        let x = match r.below(9) {
            0 | 1 => abc(1, self.reg(r), r.below(2) as u32 * r.below(3) as u32, a),
            2 => abc(71, self.reg(r), 0, a),
            3 | 4 => abc(4, a, self.reg(r), self.rk(r)),
            5 => abc(56, a, self.reg(r), self.rk(r)),
            6 => abc(58, a, self.reg(r), self.rk(r)),
            7 => abc(57, a, self.k(r), self.reg(r)),
            _ => abc(59, a, self.k(r), self.reg(r)),
        };
        self.code.push(x);
        self.code.push(0);
        self.code.len() - 1
    }
    fn patch(&mut self, at: usize, to: usize) { self.code[at] = jump(28, 0, at, to) }

    fn simple(&mut self, r: &mut Rng) {
        match r.below(46) {
            0 | 1 => { let b = self.reg(r); let a = self.new_reg(r); let c = r_below(r, 4); self.put(r, abc(7, a, b, c)) }
            2 | 3 => { let a = self.new_reg(r); let k = self.kx(r); self.put(r, abx(25, a, k)) }
            4 => { let a = self.new_reg(r); let b = r.below(3) as u32; self.put(r, abc(13, a, b, 0)) }
            5 | 6 => {
                // LOADBOOL, LOADNIL
                let n = r.below(3) as u32;
                let a = if r.chance(85) { self.live += n + 2; self.live - n - 2 } else { self.reg(r) };
                let before = self.locals.len();
                let b = u32::from(r.chance(20)); self.put(r, abc(13, a, b, 0));
                let d = self.debug;
                self.debug = if self.mild && self.locals.len() == before { 0 } else if self.mild { 100 } else { self.debug };
                self.put(r, abc(26, a + 1, a + 1 + n, 0));
                self.debug = d;
            }
            7 => { let n = r.below(4) as u32; let a = self.live; self.live += n + 1; self.put(r, abc(26, a, a + n, 0)) }
            8..=10 => { let a = self.new_reg(r); let k = self.s(r); let op = r.pick(&[6, 91]); self.put(r, abx(op, a, k)) }
            11 | 12 => { let (a, k) = (self.reg(r), self.s(r)); self.put(r, abx(27, a, k)) }
            13 | 14 => { let b = self.reg(r); let k = self.s(r); let a = self.new_reg(r); let op = r.pick(&[0, 73]); self.put(r, abc(op, a, b, k)) }
            15 | 16 => { let b = self.reg(r); let c = self.rk(r); let a = self.new_reg(r); let op = r.pick(&[10, 12]); self.put(r, abc(op, a, b, c)) }
            17..=19 => { let (a, b, c) = (self.reg(r), self.s(r), self.rk(r)); let op = r.pick(&[15, 74]); self.put(r, abc(op, a, b, c)) }
            20 => { let (a, b, c) = (self.reg(r), self.reg(r), self.rk(r)); let op = r.pick(&[16, 20]); self.put(r, abc(op, a, b, c)) }
            21 => { let (a, b, c) = (self.reg(r), self.k(r), self.rk(r)); self.put(r, abc(17, a, b, c)) }
            22..=26 => {
                // Arithmetic, with the constant left or right
                let op = 40 + r.below(12) as u32;
                let (b, c) = if op % 2 == 1 { (self.k(r), self.reg(r)) } else { (self.reg(r), self.rk(r)) };
                let a = self.new_reg(r);
                self.put(r, abc(op, a, b, c));
            }
            27 | 28 => { let b = self.reg(r); let a = self.new_reg(r); let op = 53 + r.below(3) as u32; self.put(r, abc(op, a, b, 0)) }
            29 => {
                // CONCAT
                let n = 2 + r.below(3) as u32;
                let first = self.live;
                for _ in 0..n { self.live += 1; let k = self.kx(r); let (a, s) = (self.live - 1, self.s(r)); let x = if r.chance(60) { abx(25, a, k) } else { abx(6, a, s) }; self.put(r, x) }
                self.live = first + 1;
                self.put(r, abc(60, first, first, first + n - 1));
            }
            30..=35 => self.call(r),
            36..=38 => self.table(r),
            39 | 40 if self.ups > 0 => {
                if r.chance(50) { let u = r.below(self.ups) as u32; let a = self.new_reg(r); self.put(r, abc(38, a, u, 0)) }
                else { let u = r.below(self.ups) as u32; let a = self.reg(r); let op = r.pick(&[39, 70]); self.put(r, abc(op, a, u, 0)) }
            }
            41 | 42 => self.closure(r),
            43 if self.vararg => {
                let b = r.below(4) as u32;
                let a = self.live;
                self.live += b.max(1);
                self.put(r, abc(67, a, b, 0));
            }
            _ => { let a = self.reg(r); let k = self.s(r); self.put(r, abx(27, a, k)) }
        }
    }

    fn call(&mut self, r: &mut Rng) {
        let f = self.live;
        self.live += 1;
        let mut args = r.below(4) as u32;
        match r.below(5) {
            0 | 1 => {
                let (b, c) = (self.reg(r).min(f.saturating_sub(1)), 0x100 | self.s(r));
                if r.chance(70) { self.live += 1; self.put(r, abc(8, f, b, c)); args += 1 } else { self.put(r, abc(10, f, b, c)) }
            }
            2 => { let b = self.reg(r).min(f.saturating_sub(1)); let k = self.s(r); self.put(r, abc(0, f, b, k)) }
            _ => { let k = self.s(r); let op = r_pick(r, &[6, 91]); self.put(r, abx(op, f, k)) }
        }
        let mut b = args + 1;
        while self.live < f + 1 + args {
            if self.live == f + args && self.depth < 3 && r.chance(25) {
                // The last argument is a call with any number of values
                let at = self.live;
                self.depth += 1;
                self.call(r);
                self.depth -= 1;
                let last = self.code.iter().rposition(|x| matches!(x >> 25, 2 | 30 | 69)).unwrap();
                if self.code[last] & 0xFF == at {
                    self.code[last] &= !(0x1FF << 8);
                    b = 0;
                }
                self.live = at + 1;
                continue;
            }
            self.live += 1;
            let a = self.live - 1;
            let x = match r.below(6) {
                0 | 1 => abx(25, a, self.kx(r)),
                2 => abc(7, a, r.below(f.max(1) as usize) as u32, 0),
                3 => abc(13, a, r.below(2) as u32, 0),
                4 => abc(0, a, r.below(f.max(1) as usize) as u32, self.s(r)),
                _ => abx(6, a, self.s(r)),
            };
            self.put(r, x);
        }
        let c = [1, 1, 2, 2, 2, 3, 4][r.below(7)];
        self.live = f + c - 1;
        let op = r_pick(r, &[2, 2, 30, 69]); self.put(r, abc(op, f, b, c));
    }

    fn table(&mut self, r: &mut Rng) {
        let t = self.live;
        self.live += 1;
        let b = r.below(3) as u32; self.put(r, abc(52, t, b, 0));
        for _ in 0..r.below(4) {
            let (k, c) = (self.s(r), self.rk(r));
            let op = r_pick(r, &[15, 74]); self.put(r, abc(op, t, k, c));
        }
        let groups = [0, 1, 1, 2, 3][r.below(5)];
        for g in 1..=groups {
            let n = if g < groups { 50 } else { 1 + r.below(5) as u32 };
            if t + n > 200 { break }
            for j in 1..=n {
                self.live = t + 1 + j;
                let k = self.kx(r);
                self.put(r, abx(25, t + j, k));
            }
            self.live = t + 1;
            let c = if r.chance(4) { r_pick(r, &[0, 0x100, 0x101, 5]) } else { g };
            self.put(r, abc(64, t, n, c));
        }
        if self.vararg && r.chance(40) {
            self.put(r, abc(67, t + 1, 0, 0));
            self.put(r, abc(64, t, 0, 1));
        }
        if r.chance(30) && self.depth < 2 {
            // A field that holds a table
            self.depth += 1;
            self.table(r);
            self.depth -= 1;
            let k = self.s(r);
            self.put(r, abc(15, t, k, t + 1));
            self.live = t + 1;
        }
    }

    fn closure(&mut self, r: &mut Rng) {
        if self.depth > 2 { return }
        let index = if !self.children.is_empty() && r.chance(20) { r.below(self.children.len()) } else {
            let ups = r.below(4);
            let parameters = r.below(4) as u32;
            let child = function(r, parameters, ups, self.debug, self.wide, self.depth + 1);
            self.children.push(child);
            self.children.len() - 1
        };
        let ups = self.children[index].up_values.len();
        let a = self.new_reg(r);
        self.code.push(abx(66, a, index as u32));
        for _ in 0..ups {
            let x = if r.chance(85) { abx(76, 1, self.reg(r)) } else { abx(76, 2, r.below(3) as u32) };
            self.code.push(x);
        }
        if r.chance(60) { let k = self.s(r); self.put(r, abx(27, a, k)) }
    }

    fn block(&mut self, r: &mut Rng, n: usize, level: usize) {
        let live = self.live;
        for _ in 0..n {
            if self.live > 200 || self.code.len() > 3000 { break }
            match if level > 4 { 99 } else { r.below(24) } {
                0..=2 => {
                    // if, with and/or conditions, else
                    let mut fails = vec![];
                    let mut takes = vec![];
                    for _ in 0..1 + r.below(5) / 2 {
                        let j = self.condition(r);
                        if r.chance(25) { takes.push(j) } else { fails.push(j) }
                    }
                    let start = self.code.len();
                    takes.iter().for_each(|&j| self.patch(j, start));
                    self.block(r, 1 + n / 3, level + 1);
                    if r.chance(45) {
                        self.code.push(0);
                        let j = self.code.len() - 1;
                        let start = self.code.len();
                        fails.iter().for_each(|&j| self.patch(j, start));
                        self.block(r, 1 + n / 3, level + 1);
                        let end = self.code.len();
                        self.patch(j, end);
                    } else {
                        let start = self.code.len();
                        fails.iter().for_each(|&j| self.patch(j, start));
                    }
                }
                3 => {
                    // an elseif chain
                    let mut ends = vec![];
                    let at = self.live;
                    for i in 0..2 + r.below(6) {
                        let k = 0x100 | self.k(r);
                        let x = at.saturating_sub(1);
                        self.code.push(abc(4, 0, x, if i == 0 { k } else { k }));
                        self.code.push(0);
                        let j = self.code.len() - 1;
                        let n = 1 + r.below(2);
                        self.block(r, n, level + 1);
                        self.code.push(0);
                        ends.push(self.code.len() - 1);
                        let start = self.code.len();
                        self.patch(j, start);
                    }
                    let end = self.code.len();
                    ends.iter().for_each(|&j| self.patch(j, end));
                }
                4 => {
                    // while
                    let start = self.code.len();
                    let j = if r.chance(85) { Some(self.condition(r)) } else { None };
                    self.breaks.push(j.into_iter().collect());
                    self.block(r, 1 + n / 3, level + 1);
                    let at = self.code.len();
                    self.code.push(jump(28, 0, at, start));
                    self.end_loop();
                }
                5 if !self.mild => {
                    // repeat
                    let start = self.code.len();
                    self.breaks.push(vec![]);
                    self.block(r, 1 + n / 3, level + 1);
                    let j = self.condition(r);
                    self.patch(j, start);
                    self.end_loop();
                }
                6 | 7 => {
                    // for i = a, b, c
                    let a = self.live;
                    self.live += 4;
                    for i in 0..3 {
                        let x = if r.chance(70) { abx(25, a + i, self.kx(r)) } else { abc(7, a + i, r.below(a.max(1) as usize) as u32, 0) };
                        self.put(r, x);
                    }
                    self.code.push(0);
                    let prep = self.code.len() - 1;
                    self.breaks.push(vec![]);
                    self.block(r, 1 + n / 3, level + 1);
                    let end = self.code.len();
                    self.code[prep] = jump(62, a, prep, end);
                    self.code.push(jump(63, a, end, prep + 1));
                    self.end_loop();
                    self.live = a;
                }
                8 => {
                    // for k, v in f(x)
                    let a = self.live;
                    let k = self.s(r);
                    self.live += 1;
                    self.put(r, abx(6, a, k));
                    self.live += 1;
                    let s = self.reg(r).min(a.saturating_sub(1));
                    self.put(r, abc(7, a + 1, s, 0));
                    self.live = a + 3;
                    self.put(r, abc(2, a, 2, 4));
                    self.code.push(0);
                    let to = self.code.len() - 1;
                    let count = r_pick(r, &[1, 2, 2, 2, 3]);
                    self.live = a + 3 + count;
                    self.breaks.push(vec![]);
                    self.block(r, 1 + n / 3, level + 1);
                    let test = self.code.len();
                    self.patch(to, test);
                    self.code.push(abc(14, a, 0, count));
                    self.code.push(jump(28, 0, test + 1, to + 1));
                    self.end_loop();
                    self.live = a;
                }
                9 if !self.breaks.is_empty() && level > 1 => {
                    let j = self.condition(r);
                    self.code.push(0);
                    self.breaks.last_mut().unwrap().push(self.code.len() - 1);
                    let end = self.code.len();
                    self.patch(j, end);
                }
                10 | 11 if !self.mild || r.chance(30) => {
                    // a = b == c
                    let mut trues = vec![];
                    let mut falses = vec![];
                    for _ in 0..1 + r.below(3) / 2 {
                        let j = if self.mild { let x = abc(4, r.below(2) as u32, self.reg(r), self.rk(r)); self.code.extend([x, 0]); self.code.len() - 1 } else { self.condition(r) };
                        if self.mild || r.chance(80) { trues.push(j) } else { falses.push(j) }
                    }
                    let a = self.new_reg(r);
                    let at = self.code.len();
                    self.code.push(abc(13, a, 0, 1));
                    self.code.push(abc(13, a, 1, 0));
                    trues.iter().for_each(|&j| self.patch(j, at + 1));
                    falses.iter().for_each(|&j| self.patch(j, at));
                }
                12 | 13 => {
                    // a = b and c or d, the value tested in its place
                    let a = self.live;
                    self.live += 1;
                    let mut jumps = vec![];
                    for _ in 0..1 + r.below(3) {
                        let x = match r.below(4) { 0 => abc(7, a, r.below(a.max(1) as usize) as u32, 0), 1 => abx(25, a, self.kx(r)), 2 => abx(6, a, self.s(r)), _ => abc(0, a, r.below(a.max(1) as usize) as u32, self.s(r)) };
                        self.put(r, x);
                        self.code.push(abc(r_pick(r, &[1, 71]), a, 0, r.below(2) as u32));
                        self.code.push(0);
                        jumps.push(self.code.len() - 1);
                    }
                    let x = abx(25, a, self.kx(r));
                    self.put(r, x);
                    let end = self.code.len();
                    jumps.iter().for_each(|&j| self.patch(j, end));
                }
                14 if level > 0 && r.chance(if self.mild { 10 } else { 40 }) => self.ret(r, true),
                _ => self.simple(r),
            }
        }
        if level > 0 { self.live = live }
    }

    fn end_loop(&mut self) {
        let end = self.code.len();
        for j in self.breaks.pop().unwrap() { self.patch(j, end) }
    }

    fn ret(&mut self, r: &mut Rng, always: bool) {
        match r.below(8) {
            0 | 1 => { let a = self.reg(r); self.code.push(abc(9, a, 2, 0)) }
            2 => { let a = self.live.saturating_sub(3); let n = self.live - a; self.code.push(abc(9, a, n + 1, 0)) }
            3 | 4 => {
                self.call(r);
                let last = self.code.iter().rposition(|x| matches!(x >> 25, 2 | 30 | 69)).unwrap();
                self.code.truncate(last + 1);
                let x = self.code[last];
                self.code[last] = x & 0x1FF_FFFF & !(0x1FF << 8) | r_pick(r, &[22, 68]) << 25;
                self.code.push(abc(9, x & 0xFF, 0, 0));
            }
            5 => {
                self.call(r);
                let last = self.code.iter().rposition(|x| matches!(x >> 25, 2 | 30 | 69)).unwrap();
                self.code.truncate(last + 1);
                self.code[last] &= !(0x1FF << 8);
                let a = self.code[last] & 0xFF;
                self.code.push(abc(9, a, 0, 0));
            }
            _ if always => self.code.push(abc(9, 0, 1, 0)),
            _ => {}
        }
    }
}

fn r_below(r: &mut Rng, n: usize) -> u32 { r.below(n) as u32 }
fn r_pick(r: &mut Rng, items: &[u32]) -> u32 { r.pick(items) }

fn function(r: &mut Rng, parameters: u32, ups: usize, debug: usize, wide: bool, depth: usize) -> Proto {
    let mut f = F::new(r, parameters, ups, debug, wide, depth);
    for i in 0..parameters {
        if debug > 0 && r.chance(80) {
            let mut l = string(&format!("p{i}"))[1..].to_vec();
            l.extend([0; 8]);
            f.locals.push(l);
        }
    }
    let big: usize = std::env::var("SIZE").map_or(1, |n| n.parse().unwrap());
    let n = if depth == 0 { big * (2 + r.below(10)) } else { 1 + r.below(5) };
    f.block(r, n, 0);
    f.ret(r, false);
    if r.chance(97) { f.code.push(abc(9, 0, 1, 0)) }
    // The file's own count of parameters is of those that are used
    let count = match r.below(8) { 0 => r.below(6) as u32, 1 | 2 => parameters.saturating_sub(1), _ => parameters };
    let mut p = proto(count, f.code, f.consts, ups);
    if debug > 0 && r.chance(70) {
        p.up_values = (0..ups).map(|i| string(["up", "b", "x"][i % 3])[1..].to_vec()).collect();
    }
    if r.chance(50) { let s = string(r.pick(&["Update", "Goal_Act01", "", "名"]))[1..].to_vec(); p.names = vec![s.clone(), s] }
    p.head[8] = r.below(256) as u8;
    p.children = f.children;
    p.locals = f.locals;
    p
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (count, seed): (usize, u64) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    std::fs::create_dir_all(&a[1]).unwrap();
    for i in 0..count {
        let mut r = Rng::new(seed << 32 | i as u64);
        let wide = r.chance(35);
        let debug = [0, 0, 20, 60][r.below(4)];
        let parameters = if r.chance(20) { r.below(3) as u32 } else { 0 };
        let p = function(&mut r, parameters, 0, debug, wide, 0);
        let mut h = header();
        h[10] = if wide { 8 } else { 4 };
        std::fs::write(format!("{}/c{seed}_{i:05}.hks", a[1]), write(&h, &p)).unwrap();
    }
}
