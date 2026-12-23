mod gen;
mod stack;
use std::io::Write;

pub fn put(f: &mut impl Write, source: &[u8], name: &[u8]) {
    f.write_all(&(source.len() as u32).to_le_bytes()).unwrap();
    f.write_all(source).unwrap();
    f.write_all(&(name.len() as u32).to_le_bytes()).unwrap();
    f.write_all(name).unwrap();
}

fn take<'a>(d: &mut &'a [u8]) -> &'a [u8] {
    let n = u32::from_le_bytes(d[..4].try_into().unwrap()) as usize;
    let r = &d[4..4 + n];
    *d = &d[4 + n..];
    r
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a[1].as_str() {
        "dir" => {
            let mut f = std::io::BufWriter::new(std::fs::File::create(&a[3]).unwrap());
            let mut files: Vec<_> = std::fs::read_dir(&a[2]).unwrap().map(|e| e.unwrap().path()).collect();
            files.sort();
            for p in files.iter().filter(|p| p.extension().is_some_and(|e| e == "lua")) {
                let name = format!("@{}", p.file_name().unwrap().to_string_lossy());
                put(&mut f, &std::fs::read(p).unwrap(), name.as_bytes());
            }
        }
        "gen" => {
            let mut f = std::io::BufWriter::new(std::fs::File::create(&a[4]).unwrap());
            gen::generate(a[2].parse().unwrap(), a[3].parse().unwrap(), &mut f);
        }
        "enc" => {
            let d = std::fs::read(&a[2]).unwrap();
            let mut d = &d[..];
            let (mut n, mut bad) = (0, 0);
            while !d.is_empty() {
                let message = take(&mut d).to_vec();
                let text = take(&mut d);
                n += 1;
                if (sb_lua::lua50_compiler::CompileError { message }).to_string().as_bytes() != text { bad += 1; }
            }
            println!("{n} strings, {bad} differ");
        }
        "stack" => stack::main(),
        "child" => stack::child(a[2].parse().unwrap(), a[3].parse().unwrap()),
        "big" => gen::big(&mut std::io::BufWriter::new(std::fs::File::create(&a[2]).unwrap())),
        "scripts" => gen::scripts(a[2].parse().unwrap(), a[3].parse().unwrap(), &mut std::io::BufWriter::new(std::fs::File::create(&a[4]).unwrap())),
        "numbers" => {
            let mut f = std::io::BufWriter::new(std::fs::File::create(&a[4]).unwrap());
            gen::numbers(a[2].parse().unwrap(), a[3].parse().unwrap(), &mut f);
        }
        "check" => check(&a[2], &a[3], a.get(4).map_or(5, |n| n.parse().unwrap())),
        _ => panic!(),
    }
}

fn show(b: &[u8]) -> String {
    let b = &b[..b.len().min(3000)];
    b.iter()
        .map(|&c| if (32..127).contains(&c) || c == b'\n' { (c as char).to_string() } else { format!("\\x{c:02x}") })
        .collect()
}

fn check(input: &str, output: &str, max: usize) {
    let (i, o) = (std::fs::read(input).unwrap(), std::fs::read(output).unwrap());
    let (mut i, mut o) = (&i[..], &o[..]);
    let (mut n, mut good, mut errors, mut different) = (0, 0, 0, 0);
    let mut messages = std::collections::BTreeMap::<String, usize>::new();
    while !i.is_empty() && !o.is_empty() {
        let source = take(&mut i);
        let start = std::time::Instant::now();
        let name = take(&mut i);
        let ok = o[0] == 1;
        o = &o[1..];
        let expected = take(&mut o);
        n += 1;
        let ours = sb_lua::lua50_compiler::compile(source, name);
        if start.elapsed().as_millis() > 1500 { println!("{n}: {:?} for {} bytes", start.elapsed(), source.len()); }
        let same = match &ours {
            Ok(b) => ok && b == expected,
            Err(e) => !ok && e.message == expected,
        };
        if ok { good += 1 } else {
            errors += 1;
            let m = show(expected);
            let m = m.splitn(3, ':').last().unwrap().split(" near `").next().unwrap().to_string();
            let m: String = m.chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect();
            *messages.entry(m).or_default() += 1;
        }
        if !same {
            different += 1;
            if different <= max {
                println!("---- {n} ({} bytes) {}\n{}", source.len(), show(name), show(&source[..source.len().min(max_shown())]));
                println!(">> DLL  ok={ok} {}", if ok { format!("{} bytes", expected.len()) } else { show(expected) });
                match &ours {
                    Ok(b) => {
                        let at = b.iter().zip(expected).position(|(a, b)| a != b);
                        println!(">> OURS ok {} bytes, first difference at {at:?}", b.len());
                    }
                    Err(e) => println!(">> OURS {}", show(&e.message)),
                }
            }
        }
    }
    println!("{n} programs: {good} compile, {errors} don't; {different} differ; left over: {} in, {} out", i.len(), o.len());
    if std::env::var("MESSAGES").is_ok() {
        for (m, n) in messages {
            println!("{n:8} {m}");
        }
    }
}
fn max_shown() -> usize { std::env::var("SHOWN").map_or(3000, |s| s.parse().unwrap()) }
