// params <out dir>: a small function that counts many parameters
use tools::bytecode::*;
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    for count in [0u32, 1, 100, 249, 255, 256, 257, 300, 1000, 65535, 65536, 65537, 70000, 1 << 20, 1 << 24, 150_000_000, 1 << 31, u32::MAX] {
        for (name, code) in [
            ("empty", vec![abc(9, 0, 1, 0)]),
            ("table", vec![abc(52, 0, 0, 0), abc(9, 0, 1, 0)]),
            ("vararg", vec![abc(67, 3, 2, 0), abx(27, 3, 0), abc(9, 0, 1, 0)]),
            ("use", vec![abx(27, 0, 0), abx(27, 1, 0), abc(9, 0, 1, 0)]),
            ("if", vec![abc(1, 0, 0, 0), jump(28, 0, 1, 3), abx(27, 1, 0), abc(9, 0, 1, 0)]),
        ] {
            let mut main = proto(0, vec![abx(66, 0, 0), abx(27, 0, 0), abc(9, 0, 1, 0)], vec![string("x")], 0);
            main.children.push(proto(count, code, vec![string("x")], 0));
            std::fs::write(format!("{dir}/{count:010}_{name}.hks"), write(&header(), &main)).unwrap();
        }
    }
}
