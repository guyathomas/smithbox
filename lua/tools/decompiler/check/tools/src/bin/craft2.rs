// craft2 <dir>: stripped copies of the files of a folder, and functions with many constants
use chk::*;
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    for f in std::fs::read_dir(&dir).unwrap().map(|f| f.unwrap().path()).collect::<Vec<_>>() {
        let mut p = parse(&std::fs::read(&f).unwrap());
        p.strip();
        std::fs::write(format!("{}_s", f.display()), emit(&p)).unwrap();
    }
    let s = |t: &str| K::Str([t.as_bytes(), b"\0"].concat());
    let put = |name: &str, code: Vec<u32>| {
        let mut constants = vec![s("x"), s("y"), s("f")];
        constants.resize(248, K::Nil);
        constants.extend((248..266).map(|i| K::Num((i as f64).to_bits())));
        std::fs::write(format!("{dir}/{name}"), emit(&Func { stack: 20, constants, code, ..Default::default() })).unwrap();
    };
    let ret = abc(27, 0, 1, 0);
    let mut code = vec![];
    for id in [249, 250, 255, 259, 260, 261, 262, 263] { code.extend([abx(5, 0, 0), abx(1, 1, id), abc(9, 0, 251, 1)]); }
    code.push(ret);
    put("constants_set", code);
    let mut code = vec![];
    for id in [249, 250, 255, 259, 260, 261, 262, 263] { code.extend([abx(5, 0, 0), abx(1, 1, id), abc(12, 0, 0, 1), abx(7, 0, 1)]); }
    code.push(ret);
    put("constants_add", code);
}
