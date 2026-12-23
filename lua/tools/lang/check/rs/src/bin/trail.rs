use sb_lua::lua_lang::*;
fn main() {
    for c in (0x80..=0xFFFFu32).filter_map(char::from_u32) {
        let s = c.to_string();
        let b = sb_io::encoding::encode_shift_jis(&s);
        if b.last() == Some(&b'\\') && shift_jis::find_unencodable(&s).is_some() { println!("{:04X} {c} {b:02X?} {:?}", c as u32, compile::escape_trail_bytes(&format!("\"{c}\""))); }
    }
}
