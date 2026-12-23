// expo <case> <n>: small files that could grow without bound
use sb_lua::luadec_core::LuaFile;
use sb_lua::luadec_hks::decompile;
use tools::bytecode::*;
fn simple(code: Vec<u32>) -> Vec<u8> { write(&header(), &proto(0, code, vec![string("x"), string("y"), string("f")], 0)) }
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: usize = a[2].parse().unwrap();
    let end = [abx(27, 0, 0), abc(9, 0, 1, 0)];
    let rep = |first: Vec<u32>, body: &[u32]| { let mut c = first; for _ in 0..n { c.extend(body) } c.extend(end); simple(c) };
    let data = match a[1].as_str() {
        "closures" => {
            let mut p = proto(0, vec![abc(9, 0, 1, 0)], vec![string("x")], 0);
            for _ in 0..n {
                let mut q = proto(0, vec![abx(66, 0, 0), abx(27, 0, 0), abx(66, 0, 0), abx(27, 0, 0), abc(9, 0, 1, 0)], vec![string("x")], 0);
                q.children.push(p);
                p = q;
            }
            write(&header(), &p)
        }
        "same-closure" => {
            let mut code = vec![];
            for _ in 0..n { code.extend([abx(66, 0, 0), abx(27, 0, 0)]) }
            code.push(abc(9, 0, 1, 0));
            let mut q = proto(0, code, vec![string("x")], 0);
            let mut body = vec![];
            for _ in 0..n { body.extend([abx(6, 0, 0), abx(27, 0, 0)]) }
            body.push(abc(9, 0, 1, 0));
            q.children.push(proto(0, body, vec![string("x")], 0));
            write(&header(), &q)
        }
        "add" => rep(vec![abx(6, 0, 0)], &[abc(40, 0, 0, 0)]),
        "add-move" => rep(vec![abx(6, 0, 0)], &[abc(7, 1, 0, 0), abc(40, 0, 1, 1)]),
        "add2" => rep(vec![abx(6, 0, 0)], &[abc(7, 1, 0, 0), abc(40, 0, 0, 1)]),
        "concat" => rep(vec![abx(6, 0, 0)], &[abc(7, 1, 0, 0), abc(60, 0, 0, 1)]),
        "self" => rep(vec![abx(6, 0, 0)], &[abc(8, 1, 0, 0x101), abc(2, 1, 2, 2), abc(7, 0, 1, 0)]),
        "self0" => rep(vec![abx(6, 0, 0)], &[abc(8, 0, 0, 0x101), abc(2, 0, 2, 2)]),
        "table" => rep(vec![abx(6, 0, 0)], &[abc(52, 1, 0, 0), abc(20, 1, 0, 0), abc(7, 0, 1, 0)]),
        "eq" => { let mut c = vec![abx(6, 0, 0), abx(6, 1, 0)]; for _ in 0..n { c.extend([abc(4, 0, 0, 1), abx(28, 0, 0xFFFF + 1), abc(13, 0, 0, 1), abc(13, 0, 1, 0)]) } c.extend(end); simple(c) }
        "for" => rep(vec![abx(6, 0, 0)], &[abx(25, 0, 0), abx(25, 1, 0), abx(25, 2, 0), abx(62, 0, 0xFFFF), abx(63, 0, 0xFFFF - 1)]),
        "list" => rep(vec![abc(52, 0, 0, 0)], &[abc(64, 0, 200, 1)]),
        "locals" => rep(vec![], &[abc(26, 0, 249, 0)]),
        "upvalues" => {
            let mut p = proto(0, vec![abc(9, 0, 1, 0)], vec![string("x")], n);
            let mut code = vec![abx(6, 0, 0)];
            for _ in 0..200 { code.push(abx(66, 1, 0)); code.extend(vec![abx(76, 1, 0); n]); }
            code.push(abc(9, 0, 1, 0));
            let mut q = proto(0, code, vec![string("x")], 0);
            p.up_values.truncate(n);
            q.children.push(p);
            write(&header(), &q)
        }
        _ => panic!(),
    };
    let size = data.len();
    let t = std::time::Instant::now();
    let r = LuaFile::read(&data).and_then(|f| decompile(&f));
    let peak = std::fs::read_to_string("/proc/self/status").unwrap().lines().find(|l| l.starts_with("VmHWM")).unwrap().to_string();
    println!("{} {n} ({size} bytes): {} {:.2}s {}", a[1], match r { Ok(t) => format!("text of {}", t.len()), Err(e) => e.to_string().lines().last().unwrap().to_string() }, t.elapsed().as_secs_f64(), peak.split_whitespace().skip(1).collect::<Vec<_>>().join(" "));
}
