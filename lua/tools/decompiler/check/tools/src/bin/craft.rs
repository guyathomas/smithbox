// craft <dir>: small functions made by hand for cases that were found by reading
use chk::*;
fn j(from: i32, to: i32) -> u32 { asbx(20, 0, to - from - 1) }
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    let put = |name: &str, code: Vec<u32>| {
        let s = |t: &str| K::Str([t.as_bytes(), b"\0"].concat());
        let f = Func { stack: 20, constants: vec![s("x"), s("y"), s("f")], code, ..Default::default() };
        std::fs::write(format!("{dir}/{name}"), emit(&f)).unwrap();
    };
    let ret = abc(27, 0, 1, 0);
    let eq = abc(21, 0, 250, 251);
    // A condition whose branches set a register and come back to the condition itself
    put("own_follow", vec![j(0, 6), abc(2, 0, 1, 0), eq, j(3, 1), abc(2, 0, 0, 0), j(5, 2), ret]);
    put("own_follow2", vec![abx(5, 0, 0), eq, j(2, 8), abc(2, 0, 1, 0), eq, j(5, 3), abc(2, 0, 0, 0), j(7, 4), abx(7, 0, 1), ret]);
    // A value of a condition in a loop, and two of them after each other
    put("bool_loop", vec![eq, j(1, 3), abc(2, 0, 0, 1), abc(2, 0, 1, 0), abx(7, 0, 0), j(5, 0), ret]);
    put("bool_chain", vec![eq, j(1, 3), abc(2, 0, 0, 1), abc(2, 0, 1, 0), abc(21, 0, 0, 250), j(5, 7), abc(2, 0, 0, 1), abc(2, 0, 1, 0), abx(7, 0, 0), ret]);
    // Breaks whose rest can't be reached
    put("break_rest", vec![eq, j(1, 9), j(2, 9), eq, j(4, 9), j(5, 9), eq, j(7, 9), j(8, 0), abx(7, 0, 0), ret]);
    put("break_rest2", vec![eq, j(1, 10), j(2, 10), eq, j(4, 10), j(5, 0), j(6, 10), eq, j(8, 10), j(9, 0), abx(5, 0, 0), ret]);
}
