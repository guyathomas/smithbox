// names <luac> <dir>: the local variable with a character before or after "("
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let f = chk::parse(&std::fs::read(&a[1]).unwrap());
    let mut put = |tag: String, name: Vec<u8>| {
        let mut g = f.clone();
        g.locals[0].0 = [name, vec![0]].concat();
        std::fs::write(format!("{}/{tag}", a[2]), chk::emit(&g)).unwrap();
    };
    for b in 0..=255u8 {
        put(format!("before_{b:02x}"), vec![b, b'(', b'x']);
        put(format!("after_{b:02x}"), vec![b'(', b, b'x']);
        put(format!("twice_{b:02x}"), vec![b, b, b'(', b'x']);
        for l in [0x81, 0x82, 0x84, 0x87, 0x99, 0xFA] { put(format!("sj_{l:02x}{b:02x}"), vec![l, b, b'(', b'x']); put(format!("sjafter_{l:02x}{b:02x}"), vec![b'(', l, b, b'x']); }
    }
}
