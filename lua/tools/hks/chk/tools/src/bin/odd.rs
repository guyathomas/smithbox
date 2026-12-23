// odd <out dir>: single cases that no random file has
use tools::bytecode::*;
fn local(name: &str, start: u32) -> Vec<u8> {
    let mut l = string(name)[1..].to_vec();
    l.extend(start.to_be_bytes());
    l.extend(9u32.to_be_bytes());
    l
}
fn main() {
    let out = std::env::args().nth(1).unwrap();
    let save = |name: &str, p: &Proto| std::fs::write(format!("{out}/{name}.hks"), write(&header(), p)).unwrap();
    let ks = || vec![string("x"), string("y"), string("f")];
    let code = || vec![abx(6, 0, 0), abx(6, 1, 1), abc(2, 0, 2, 2), abx(27, 0, 2), abc(7, 3, 0, 0), abx(27, 3, 1), abc(9, 0, 1, 0)];
    for (i, name) in ["\u{AD}(for", "\u{200D}(x", "\0(x", "(\u{301}x", "a\u{301}", "\u{FEFF}(x", "\u{FEFF}x", "(", ""].iter().enumerate() {
        let mut p = proto(0, code(), ks(), 0);
        p.locals = vec![local(name, 1), local("z", 3), local(name, 3), local("z", 5)];
        save(&format!("name{i}"), &p);
    }
    // Strings that start with a byte order mark, or end in the middle of a character
    for (i, s) in ["\u{FEFF}x", "\u{FEFF}", "a\0b", "\r\n", "\r", "\u{2028}", "x\u{FFFD}"].iter().enumerate() {
        let mut p = proto(0, vec![abx(25, 0, 0), abx(27, 0, 1), abc(15, 0, 0, 0x100), abx(27, 0, 0), abc(9, 0, 1, 0)], vec![string(s), string("y")], 0);
        p.head[8] = 2;
        save(&format!("string{i}"), &p);
    }
    for (i, bytes) in [&b"\xE3\x81"[..], b"\xF0\x90\x80", b"\xED\xA0\x80", b"\xC0\x80", b"\xF8\x88\x80\x80\x80", b"\xE3x\x81", b"\xF4\x90\x80\x80", b"\x80\x80", b"\xF0\x9F\x98\x80"].iter().enumerate() {
        let mut c = vec![4];
        c.extend((bytes.len() as u64 + 1).to_be_bytes());
        c.extend(*bytes);
        c.push(0);
        save(&format!("bytes{i}"), &proto(0, vec![abx(25, 0, 0), abx(27, 0, 1), abc(9, 0, 1, 0)], vec![c, string("y")], 0));
    }
    // Lengths of 64 bits of which the C# takes 32
    for (i, len) in [0x1_0000_0002u64, 0x1_0000_0000, 0x8000_0000, 0xFFFF_FFFF_0000_0002, 1].iter().enumerate() {
        let mut c = vec![4];
        c.extend(len.to_be_bytes());
        c.extend(b"q\0");
        if *len == 1 { c.pop(); c.pop(); c.push(0) }
        save(&format!("length{i}"), &proto(0, vec![abx(25, 0, 0), abx(27, 0, 1), abc(9, 0, 1, 0)], vec![c, string("y")], 0));
    }
    // Numbers
    for (i, n) in [1e-45f32, f32::MAX, f32::MIN_POSITIVE, -0.0, 0.1, 16777217.0, 1e21, 123456790.0, 5e-324f64 as f32, f32::NEG_INFINITY, f32::from_bits(0xFFC0_0001)].iter().enumerate() {
        let c = [vec![3], n.to_be_bytes().to_vec()].concat();
        save(&format!("number{i}"), &proto(0, vec![abc(52, 0, 0, 0), abx(25, 1, 0), abc(20, 0, 1, 1), abc(15, 0, 0, 0x101), abx(6, 2, 1), abc(40, 3, 2, 0x100), abx(27, 3, 1), abx(27, 0, 1), abc(9, 0, 1, 0)], vec![c, string("y")], 0));
    }
    // Booleans that are neither 0 nor 1, and odd types
    for (i, c) in [vec![1, 2], vec![1, 255], vec![2], vec![5], vec![13, 0, 0, 0, 0, 0, 0, 0, 0], vec![11, 0, 0, 0, 0, 0, 0, 0, 0]].into_iter().enumerate() {
        save(&format!("type{i}"), &proto(0, vec![abx(25, 0, 0), abx(27, 0, 1), abc(9, 0, 1, 0)], vec![c, string("y")], 0));
    }
    // Names of parameters: more than there are, and a function whose locals start at 0 without parameters
    for n in 0..4 {
        let mut p = proto(0, vec![abx(66, 0, 0), abx(27, 0, 0), abc(9, 0, 1, 0)], ks(), 0);
        let mut c = proto(n, vec![abc(7, 2, 0, 0), abx(27, 2, 1), abx(27, 1, 1), abc(9, 0, 1, 0)], ks(), 0);
        c.locals = vec![local("a", 0), local("(b", 0), local("c", 0), local("d", 1)];
        p.children.push(c);
        save(&format!("parameters{n}"), &p);
    }
    // Every opcode with operands in all forms, alone between uses of its registers
    for op in 0..128u32 {
        for (i, (a, b, c)) in [(0, 1, 2), (1, 0, 0x100), (2, 2, 0x101), (0, 0, 0), (1, 3, 1), (255, 1, 1), (3, 255, 2), (0, 1, 0x1FF)].into_iter().enumerate() {
            let mut code: Vec<u32> = (0..4).map(|x| abx(6, x, x % 3)).collect();
            code.push(abc(op, a, b, c));
            if matches!(op, 1 | 71 | 4 | 56..=59 | 14) { code.push(jump(28, 0, code.len(), code.len() + 2)) }
            code.extend((0..4).map(|x| abx(27, x, x % 3)));
            code.push(abc(9, 0, 1, 0));
            let mut p = proto(0, code, ks(), 2);
            for l in 3..8 { p.locals.push(local("l", l)) }
            let mut m = proto(0, vec![abx(6, 0, 0), abx(6, 1, 1), abx(66, 2, 0), abx(76, 1, 0), abx(76, 1, 1), abx(27, 2, 0), abc(9, 0, 1, 0)], ks(), 0);
            m.children.push(p);
            save(&format!("op{op:03}_{i}"), &m);
        }
    }
}
