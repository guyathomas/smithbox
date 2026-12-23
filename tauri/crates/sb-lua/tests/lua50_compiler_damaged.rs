//! Odd sources end in bytecode or an error: no panic, no stack overflow, and no waiting.

use sb_lua::lua50_compiler::compile;
use std::time::{Duration, Instant};

const SCRIPT: &str = "-- 行動\nlocal t, u = { [0] = \"なし\"; 1, 2, n = 3, f() }, 1.5e3\n\
    function a.b:c(x, ...) if x ~= nil and not (t[x] == u or x < 1) then return self:d(x - 1)[2], arg.n end end\n\
    for i = 1, 10, 2 do while i <= t.n do local v = function() return i, u end if v then break end end end\n\
    for k, v in pairs(t) do repeat t[k], u = v, -k ^ 2 until k == [[ x\n]] or v .. 'a\\065\\\n' == '' end\n\
    --[[ [[ ]] ]] return t and u or a.b(t { 1 } 'x')\n";

/// A generator that needs no crate (SplitMix64).
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
}

/// Compiles on a thread with the stack that the main thread has on Windows.
fn on_small_stack(test: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(1 << 20).spawn(test).unwrap().join().unwrap();
}

#[test]
fn damaged_scripts() {
    let script = sb_io::encoding::encode_shift_jis(SCRIPT);
    compile(&script, b"@a.lua").unwrap();
    for end in 0..script.len() {
        let _ = compile(&script[..end], b"@a.lua");
    }
    let mut random = Random(1);
    for _ in 0..20_000 {
        let mut source = script.clone();
        for _ in 0..=random.below(4) {
            let at = random.below(source.len());
            let end = (at + 1 + random.below(20)).min(source.len());
            match random.below(4) {
                0 => source[at] = random.below(256) as u8,
                1 => drop(source.drain(at..end)),
                2 => source.insert(at, b"(){}[]=,;.'\"\\-\n~"[random.below(16)]),
                _ => {
                    let piece = source[at..end].to_vec();
                    let to = random.below(source.len());
                    source.splice(to..to, piece);
                }
            }
        }
        let _ = compile(&source, b"@a.lua");
    }
}

/// Lua's own limit on nesting, 200 levels, has to come before the end of the stack.
#[test]
fn deep_nesting() {
    // What opens a level, and what closes it, if a complete source is possible
    let forms = [
        ("(", ")"),
        ("{", "}"),
        ("{a = ", "}"),
        ("{b, ", "}"),
        ("{[", "] = 1}"),
        ("f(", ")"),
        ("f{", "}"),
        ("a[", "]"),
        ("a:b(", ")"),
        ("a + a * a ^ -(", ")"),
        ("a and a == a .. a + a * a ^ -(", ")"),
        ("not ", ""),
        ("a .. ", ""),
        ("a ^ ", ""),
        ("- ", ""),
        ("function() return ", " end"),
        ("{function() return ", " end}"),
        ("{[function() return ", " end] = 1}"),
        ("function() x = ", " end"),
        ("function() a[", "] = 1 end"),
        ("function() a, b[", "] = 1 end"),
        ("function() f(", ") end"),
        ("function() local a = ", " end"),
        ("function() if ", " then end end"),
        ("function() if a then elseif ", " then end end"),
        ("function() while ", " do end end"),
        ("function() repeat until ", " end"),
        ("function() for i = ", ", 1 do end end"),
        ("function() for i in ", " do end end"),
        ("function() do if a then else while a do repeat return ", " until a end end end end"),
        ("function() for i = 1, 2 do for i in f do return ", " end end end"),
        ("function() function f() local function g() return ", " end end end"),
    ];
    on_small_stack(move || {
        for (open, close) in forms {
            let nested = |depth: usize| format!("x = {}a{}", open.repeat(depth), close.repeat(depth));
            let mut depth = 1;
            while compile(nested(depth).as_bytes(), b"@a.lua").is_ok() {
                depth += 1;
            }
            assert!(depth > 20, "{open}: {depth}");
            let error = compile(nested(depth).as_bytes(), b"@a.lua").unwrap_err().to_string();
            let limits = ["too many syntax levels", "too complex"];
            assert!(limits.iter().any(|limit| error.contains(limit)), "{open}: {error}");
            compile(format!("x = {}", open.repeat(100_000)).as_bytes(), b"@a.lua").unwrap_err();
        }
    });
}

/// The C code recurses for every variable of an assignment, and the DLL ends the program somewhere near 10,000.
#[test]
fn long_assignments() {
    on_small_stack(|| {
        for (first, target) in [("", "a, "), ("local t, u ", "t.x, u, "), ("local t, u ", "t.x, t[u], ")] {
            let source = format!("{first}{}b = 1", target.repeat(200_000));
            let error = compile(source.as_bytes(), b"@a.lua").unwrap_err();
            assert_eq!(error.to_string(), "a.lua:1: function or expression too complex near `<eof>'");
        }
    });
}

/// Lua walks through all jumps to a place for each one it adds, which takes minutes for these.
#[test]
fn many_jumps_to_one_place() {
    let start = Instant::now();
    for (open, repeated, close) in [
        ("x = a", " and b", ""),
        ("x = a", " or b", ""),
        ("x = a", " or b and c", ""),
        ("if a then ", "elseif b then ", "end"),
        ("while a do ", "if b then break end ", "end"),
        // The code of a loop's condition is moved, which must not lose where the lists around it end
        ("while a do ", "if b then break end while c do end ", "end"),
        ("if a then ", "elseif b then while c do end ", "end"),
        // Each jump is the new start of a list that grows
        ("if a then ", "elseif false and b == c then if false then end ", "end"),
    ] {
        let _ = compile(format!("{open}{}{close}", repeated.repeat(100_000)).as_bytes(), b"@a.lua");
    }
    assert!(start.elapsed() < Duration::from_secs(60), "{:?}", start.elapsed());
}
