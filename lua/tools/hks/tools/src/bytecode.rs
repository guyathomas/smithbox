//! Reading and writing Havok Script bytecode, for the tools that damage it and make their own

#[derive(Clone, Default)]
pub struct Proto {
    /// unknown, count of parameters, flags, slots, unknown
    pub head: Vec<u8>,
    pub code: Vec<u32>,
    pub constants: Vec<Vec<u8>>, // tag and value
    pub unknown: Vec<u8>,
    pub lines: Vec<u8>, // begin and end
    pub names: Vec<Vec<u8>>, // path and name
    pub code_lines: Vec<u8>,
    pub locals: Vec<Vec<u8>>, // name with length, start, end
    pub up_values: Vec<Vec<u8>>,
    pub children: Vec<Proto>,
}

struct R<'a>(&'a [u8], usize, usize);

impl R<'_> {
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        self.1 += n;
        self.0[self.1 - n..self.1].to_vec()
    }
    fn int(&mut self) -> usize {
        u32::from_be_bytes(self.bytes(4).try_into().unwrap()) as usize
    }
    fn string(&mut self) -> Vec<u8> {
        assert_eq!(self.int(), 0);
        let n = self.int();
        let mut out = (n as u64).to_be_bytes().to_vec();
        out.extend(self.bytes(n));
        out
    }
    fn proto(&mut self) -> Proto {
        let mut p = Proto { head: self.bytes(17), ..Default::default() };
        let n = self.int();
        self.1 = self.1.next_multiple_of(4);
        p.code = (0..n).map(|_| self.int() as u32).collect();
        p.constants = (0..self.int())
            .map(|_| {
                let mut c = self.bytes(1);
                c.extend(match c[0] {
                    1 => self.bytes(1),
                    3 => self.bytes(self.2),
                    4 => self.string(),
                    _ => vec![],
                });
                c
            })
            .collect();
        p.unknown = self.bytes(8);
        let (locals, up_values) = (self.int(), self.int());
        p.lines = self.bytes(8);
        p.names = vec![self.string(), self.string()];
        p.code_lines = self.bytes(4 * n);
        p.locals = (0..locals)
            .map(|_| {
                let mut l = self.string();
                l.extend(self.bytes(8));
                l
            })
            .collect();
        p.up_values = (0..up_values).map(|_| self.string()).collect();
        p.children = (0..self.int()).map(|_| self.proto()).collect();
        p
    }
}

/// The header up to 0xEE, and the main function
pub fn read(data: &[u8]) -> (Vec<u8>, Proto) {
    let mut r = R(data, 0xEE, data[10].into());
    let p = r.proto();
    assert_eq!(r.1, data.len());
    (data[..0xEE].to_vec(), p)
}

fn write_proto(p: &Proto, out: &mut Vec<u8>) {
    let int = |out: &mut Vec<u8>, n: usize| out.extend((n as u32).to_be_bytes());
    out.extend(&p.head);
    int(out, p.code.len());
    out.resize(out.len().next_multiple_of(4), 0);
    p.code.iter().for_each(|c| out.extend(c.to_be_bytes()));
    int(out, p.constants.len());
    p.constants.iter().for_each(|l| out.extend(l));
    out.extend(&p.unknown);
    int(out, p.locals.len());
    int(out, p.up_values.len());
    out.extend(&p.lines);
    p.names.iter().for_each(|l| out.extend(l));
    let mut code_lines = p.code_lines.clone();
    code_lines.resize(4 * p.code.len(), 0);
    out.extend(code_lines);
    p.locals.iter().chain(&p.up_values).for_each(|l| out.extend(l));
    int(out, p.children.len());
    p.children.iter().for_each(|c| write_proto(c, out));
}

pub fn write(header: &[u8], p: &Proto) -> Vec<u8> {
    let mut out = header.to_vec();
    write_proto(p, &mut out);
    out
}

pub fn protos<'a>(p: &'a mut Proto, out: &mut Vec<*mut Proto>) {
    out.push(p);
    for c in &mut p.children {
        protos(c, out);
    }
}

/// A file's header with numbers of 4 bytes
pub fn header() -> Vec<u8> {
    let mut header = vec![0x1B, b'L', b'u', b'a', 0x51, 0x0E, 0, 4, 8, 4, 4, 0];
    header.resize(0xEE, 0);
    header
}

pub fn string(s: &str) -> Vec<u8> {
    let mut c = vec![4];
    c.extend((s.len() as u64 + 1).to_be_bytes());
    c.extend(s.bytes());
    c.push(0);
    c
}

/// A function without debug information
pub fn proto(parameters: u32, code: Vec<u32>, constants: Vec<Vec<u8>>, up_values: usize) -> Proto {
    let mut head = vec![0; 4];
    head.extend(parameters.to_be_bytes());
    head.push(0);
    head.extend(20u32.to_be_bytes());
    head.extend([0; 4]);
    Proto {
        head,
        code,
        constants,
        unknown: vec![0; 8],
        lines: vec![0; 8],
        names: vec![vec![0; 8]; 2],
        up_values: vec![vec![0; 8]; up_values],
        ..Default::default()
    }
}

pub fn abc(op: u32, a: u32, b: u32, c: u32) -> u32 {
    op << 25 | (b & 0xFF) << 17 | (c & 0x1FF) << 8 | a & 0xFF
}

pub fn abx(op: u32, a: u32, bx: u32) -> u32 {
    op << 25 | (bx & 0x1FFFF) << 8 | a & 0xFF
}

pub fn jump(op: u32, a: u32, from: usize, to: usize) -> u32 {
    abx(op, a, (to as i64 - from as i64 - 1 + 0xFFFF) as u32)
}
