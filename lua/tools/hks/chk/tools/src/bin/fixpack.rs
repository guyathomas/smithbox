// fixpack <pack>: cuts a pack after its last whole entry
use std::io::{Read, Seek, SeekFrom};
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let mut f = std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
    let len = f.metadata().unwrap().len();
    let (mut good, mut n) = (0u64, 0);
    'all: loop {
        let mut at = good;
        let mut skip = |at: &mut u64, f: &mut std::fs::File| -> Option<u32> {
            let mut b = [0; 4];
            f.seek(SeekFrom::Start(*at)).ok()?;
            f.read_exact(&mut b).ok()?;
            *at += 4;
            Some(u32::from_le_bytes(b))
        };
        let Some(l) = skip(&mut at, &mut f) else { break };
        at += u64::from(l) + 1;
        let Some(l) = skip(&mut at, &mut f) else { break };
        at += u64::from(l);
        let Some(irs) = skip(&mut at, &mut f) else { break };
        for _ in 0..2 * irs {
            let Some(l) = skip(&mut at, &mut f) else { break 'all };
            at += u64::from(l);
        }
        if at > len { break }
        good = at;
        n += 1;
    }
    f.set_len(good).unwrap();
    println!("{n} entries, {good} of {len} bytes");
}
