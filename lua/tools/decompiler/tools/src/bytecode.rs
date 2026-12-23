//! Reading and writing Lua 5.0 bytecode, for the tools that strip and damage it

#[derive(Clone, Default)]
pub struct Proto {
    pub source: Vec<u8>, // with its length
    pub line: [u8; 4],
    pub nums: [u8; 4], // nups, numparams, is_vararg, maxstack
    pub lines: Vec<[u8; 4]>,
    pub locals: Vec<Vec<u8>>, // name with length, start, end
    pub up_values: Vec<Vec<u8>>,
    pub constants: Vec<Vec<u8>>, // tag and value
    pub children: Vec<Proto>,
    pub code: Vec<u32>,
}

struct R<'a>(&'a [u8], usize);

impl R<'_> {
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        self.1 += n;
        self.0[self.1 - n..self.1].to_vec()
    }
    fn four(&mut self) -> [u8; 4] {
        self.bytes(4).try_into().unwrap()
    }
    fn int(&mut self) -> usize {
        u32::from_le_bytes(self.four()) as usize
    }
    fn string(&mut self) -> Vec<u8> {
        let n = self.int();
        assert_eq!(self.int(), 0);
        let mut out = (n as u64).to_le_bytes().to_vec();
        out.extend(self.bytes(n));
        out
    }
    fn proto(&mut self) -> Proto {
        let mut p = Proto { source: self.string(), line: self.four(), nums: self.four(), ..Default::default() };
        p.lines = (0..self.int()).map(|_| self.four()).collect();
        p.locals = (0..self.int())
            .map(|_| {
                let mut l = self.string();
                l.extend(self.bytes(8));
                l
            })
            .collect();
        p.up_values = (0..self.int()).map(|_| self.string()).collect();
        p.constants = (0..self.int())
            .map(|_| {
                let tag = self.bytes(1)[0];
                let mut c = vec![tag];
                c.extend(match tag {
                    3 => self.bytes(8),
                    4 => self.string(),
                    _ => vec![],
                });
                c
            })
            .collect();
        p.children = (0..self.int()).map(|_| self.proto()).collect();
        p.code = (0..self.int()).map(|_| u32::from_le_bytes(self.four())).collect();
        p
    }
}

pub fn read(data: &[u8]) -> (Vec<u8>, Proto) {
    // ESC Lua, version, endian, int, size_t, instruction, op, a, b, c, number size, number
    let header = data[..22].to_vec();
    let mut r = R(data, 22);
    let p = r.proto();
    assert_eq!(r.1, data.len());
    (header, p)
}

fn write_proto(p: &Proto, out: &mut Vec<u8>) {
    let int = |out: &mut Vec<u8>, n: usize| out.extend((n as u32).to_le_bytes());
    out.extend(&p.source);
    out.extend(p.line);
    out.extend(p.nums);
    int(out, p.lines.len());
    p.lines.iter().for_each(|l| out.extend(l));
    for list in [&p.locals, &p.up_values, &p.constants] {
        int(out, list.len());
        list.iter().for_each(|l| out.extend(l));
    }
    int(out, p.children.len());
    p.children.iter().for_each(|c| write_proto(c, out));
    int(out, p.code.len());
    p.code.iter().for_each(|c| out.extend(c.to_le_bytes()));
}

pub fn write(header: &[u8], p: &Proto) -> Vec<u8> {
    let mut out = header.to_vec();
    write_proto(p, &mut out);
    out
}

pub fn strip(p: &mut Proto) {
    p.source = vec![0; 8];
    p.lines.clear();
    p.locals.clear();
    p.up_values.clear();
    p.children.iter_mut().for_each(strip);
}

pub fn protos<'a>(p: &'a mut Proto, out: &mut Vec<*mut Proto>) {
    out.push(p);
    for c in &mut p.children {
        protos(c, out);
    }
}
