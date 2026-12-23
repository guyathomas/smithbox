use tools::bytecode::*;
fn main() {
    let ks = || vec![string("__index"), string("M"), string("f")];
    let save = |n: &str, c: Vec<u32>| std::fs::write(format!("own/{n}.hks"), write(&header(), &proto(0, c, ks(), 0))).unwrap();
    // local M = {} M.__index = M  and what may come after
    save("a_only", vec![abc(52, 0, 0, 0), abc(15, 0, 0, 0), abc(9, 0, 1, 0)]);
    save("b_global", vec![abc(52, 0, 0, 0), abc(15, 0, 0, 0), abx(27, 0, 1), abc(9, 0, 1, 0)]);
    save("c_used", vec![abc(52, 0, 0, 0), abc(15, 0, 0, 0), abx(27, 0, 1), abx(27, 0, 2), abc(9, 0, 1, 0)]);
    save("d_return", vec![abc(52, 0, 0, 0), abc(15, 0, 0, 0), abc(9, 0, 2, 0), abc(9, 0, 1, 0)]);
}
