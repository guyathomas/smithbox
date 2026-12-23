// half pack: many halfway numbers with an integer part of `b` bits; half show: how often the DLL differs from Rust
use std::io::Write;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut seed = 12345u64;
    let mut next = || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); let x = seed ^ (seed >> 33); x.wrapping_mul(0xff51afd7ed558ccd) ^ (x >> 29) };
    let mut list = vec![];
    for b in 1..=53u32 { for i in 0..4000 {
        let int = (1u64 << (b - 1)) | (next() & ((1u64 << (b - 1)) - 1));
        let fb = 53 - b; // fraction bits kept, one more makes it halfway
        let fr = (next() & ((1u64 << (fb + 1)) - 1)) | 1;
        let fr = if i % 4 == 0 { fr & 0xff | 1 } else { fr };
        let fr = fr & ((1u64 << (fb + 1)) - 1);
        // decimal of fr / 2^(fb+1)
        let mut s = String::new();
        let mut r = fr as u128; let d = 1u128 << (fb + 1);
        while r != 0 { r *= 10; s.push((b'0' + (r / d) as u8) as char); r %= d; }
        list.push((b, int, fr, fb, format!("{int}.{s}")));
    } }
    if a[1] == "pack" {
        let mut f = std::io::BufWriter::new(std::fs::File::create(&a[2]).unwrap());
        for l in &list { let t = format!("x={}", l.4); f.write_all(&(t.len() as u32).to_le_bytes()).unwrap(); f.write_all(t.as_bytes()).unwrap(); f.write_all(&2u32.to_le_bytes()).unwrap(); f.write_all(b"@n").unwrap(); }
    } else {
        let d = std::fs::read(&a[2]).unwrap(); let mut p = 0;
        let mut c = std::collections::BTreeMap::<u32, (u32, u32)>::new();
        let mut shown = 0;
        for l in &list {
            let n = u32::from_le_bytes([d[p+1], d[p+2], d[p+3], d[p+4]]) as usize; let r = &d[p+5..p+5+n]; p += 5 + n;
            // constants: search 03 type byte: name const at known place: after header 22, source 8+3, etc. find by our own
            let v: f64 = l.4.parse().unwrap();
            let find = |x: f64| r.windows(8).any(|w| w == x.to_le_bytes());
            let e = c.entry(l.0).or_default();
            e.0 += 1;
            if !find(v) { e.1 += 1; let up = f64::from_bits(v.to_bits() + 1); let dn = f64::from_bits(v.to_bits() - 1);
                if shown < 40 { shown += 1; println!("{} bits {} fr {:0w$b} rust {:016x} dll {}", l.4, l.0, l.2, v.to_bits(), if find(up) { "up" } else if find(dn) { "down" } else { "?" }, w = l.3 as usize + 1); } }
        }
        println!("{c:?}");
    }
}
