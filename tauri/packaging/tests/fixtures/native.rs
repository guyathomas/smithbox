//! Representative header fields for in-memory archives. None of the test
//! files contain machine code, and every target can be checked on any host.
pub fn image(target: &str, dll: bool) -> Vec<u8> {
    let mut bytes = vec![0; 512];
    match target {
        "linux-x86_64" => {
            bytes[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
            // ET_DYN, EM_X86_64, current version and a nonzero entry point.
            bytes[16..26].copy_from_slice(&[3, 0, 62, 0, 1, 0, 0, 0, 0, 16]);
        }
        "macos-aarch64" => {
            bytes[..8].copy_from_slice(&[0xcf, 0xfa, 0xed, 0xfe, 12, 0, 0, 1]);
            bytes[12] = 2; // MH_EXECUTE
            bytes[16] = 1; // one load command
            bytes[20] = 56; // sizeofcmds
            bytes[32] = 12; // LC_LOAD_DYLIB
            bytes[36] = 56; // cmdsize
            bytes[40] = 24; // name offset
            let name = b"/usr/lib/libSystem.B.dylib\0";
            bytes[56..56 + name.len()].copy_from_slice(name);
        }
        "windows-x86_64" => {
            bytes[..2].copy_from_slice(b"MZ");
            bytes[60] = 128;
            let pe = &mut bytes[128..];
            pe[..6].copy_from_slice(b"PE\0\0\x64\x86");
            pe[20] = 240;
            pe[22] = 2;
            pe[23] = if dll { 0x20 } else { 0 };
            pe[24..26].copy_from_slice(&[0x0b, 2]); // PE32+
        }
        _ => panic!("Unsupported fixture platform {target}"),
    }
    bytes
}
