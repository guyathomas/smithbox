//! Validate native headers in the same byte stream that goes into the
//! package or staging directory. No code from a release has to run.
use crate::layout::Layout;
use sb_contract::{AppError, Result};
use std::io::{self, Read, Write};

#[derive(Clone, Copy)]
pub(crate) enum Format {
    ElfX64,
    PeX64,
    MachArm64,
}

impl Layout {
    pub(crate) fn copy_checked(&self, path: &str, mut source: impl Read, output: &mut impl Write) -> Result<u64> {
        let dll = self.decoder_libraries().contains(&path);
        if !dll && !self.executable(path) {
            let size = io::copy(&mut source, output)?;
            if size == 0
                && (crate::layout::DECODER_NOTICES.contains(&path)
                    || matches!(
                        path,
                        "LICENSE" | "Licenses/THIRD-PARTY-NOTICES.txt" | "Licenses/vgmstream/COPYING.txt"
                    ))
            {
                return Err(AppError::invalid("The package contains an empty license or notice.").with_details(path));
            }
            return Ok(size);
        }

        // PE headers follow a variable-length DOS stub. Bound the probe
        // independently of the file size and of any offsets in the header.
        let mut header = Vec::new();
        source.by_ref().take(64 * 1024).read_to_end(&mut header)?;
        let matches = match self.format {
            Format::ElfX64 => elf_x64(&header),
            Format::PeX64 => pe_x64(&header, dll),
            Format::MachArm64 => mach_arm64(&header),
        };
        if !matches {
            return Err(AppError::invalid("Invalid native binary for the selected platform.").with_details(path));
        }
        if matches!(self.format, Format::MachArm64) && path == self.decoder && !system_libraries_only(&header) {
            return Err(AppError::invalid(
                "The Apple silicon decoder must link only to macOS system libraries. Build it with packaging/build-decoder.sh.",
            ));
        }
        Ok(io::copy(&mut header.as_slice().chain(source), output)?)
    }
}

fn elf_x64(bytes: &[u8]) -> bool {
    // Little-endian ELF64. A position-independent executable uses ET_DYN
    // just like a shared object, so require an entry point as well.
    bytes.len() >= 64
        && bytes.starts_with(b"\x7fELF\x02\x01\x01")
        && matches!(bytes[16..18], [2 | 3, 0])
        && bytes[18..20] == 62_u16.to_le_bytes() // EM_X86_64
        && bytes[20..24] == 1_u32.to_le_bytes()
        && bytes[24..32] != [0; 8]
}

fn pe_x64(bytes: &[u8], dll: bool) -> bool {
    if bytes.len() < 64 || !bytes.starts_with(b"MZ") {
        return false;
    }
    let offset = u32::from_le_bytes(bytes[60..64].try_into().unwrap()) as usize;
    let Some(pe) = bytes.get(offset..) else { return false };
    if offset < 64 || pe.len() < 24 || !pe.starts_with(b"PE\0\0") {
        return false;
    }
    let optional = u16::from_le_bytes([pe[20], pe[21]]) as usize;
    let flags = u16::from_le_bytes([pe[22], pe[23]]);
    pe[4..6] == 0x8664_u16.to_le_bytes() // IMAGE_FILE_MACHINE_AMD64
        && flags & 0x0002 != 0 // IMAGE_FILE_EXECUTABLE_IMAGE
        && (flags & 0x2000 != 0) == dll // IMAGE_FILE_DLL
        && optional >= 112
        && pe.len() >= 24 + optional
        && pe[24..26] == 0x20b_u16.to_le_bytes() // PE32+
}

fn mach_arm64(bytes: &[u8]) -> bool {
    bytes.len() >= 32
        && bytes[0..4] == 0xfeedfacf_u32.to_le_bytes() // MH_MAGIC_64
        && bytes[4..8] == 0x0100000c_u32.to_le_bytes() // CPU_TYPE_ARM64
        && bytes[12..16] == 2_u32.to_le_bytes() // MH_EXECUTE
        && bytes[16..20] != [0; 4] // ncmds
}

// The r2168 macOS download depends on absolute Homebrew paths. Check the
// dylib load commands without executing an untrusted binary, even on Linux.
// A 64-bit Mach header is 32 bytes and each load command is 8-byte aligned.
fn system_libraries_only(header: &[u8]) -> bool {
    let word = |b: &[u8]| u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
    let count = word(&header[16..]);
    let Some(mut commands) = header[32..].get(..word(&header[20..])) else { return false };
    let mut loaded = false;
    for _ in 0..count {
        if commands.len() < 8 {
            return false;
        }
        let size = word(&commands[4..]);
        if size < 8 || !size.is_multiple_of(8) || size > commands.len() {
            return false;
        }
        let (command, rest) = commands.split_at(size);
        commands = rest;
        // LC_LOAD_DYLIB and its weak, re-export, lazy and upward variants.
        if !matches!(word(command) & 0x7fff_ffff, 0x0c | 0x18 | 0x1f | 0x20 | 0x23) {
            continue;
        }
        if size < 24 {
            return false;
        }
        let start = word(&command[8..]);
        if start < 24 || start >= size {
            return false;
        }
        let Some(length) = command[start..].iter().position(|b| *b == 0) else { return false };
        let name = &command[start..start + length];
        if !(name.starts_with(b"/usr/lib/") || name.starts_with(b"/System/Library/"))
            || name.split(|b| *b == b'/').any(|part| part == b"..")
        {
            return false;
        }
        loaded = true;
    }
    loaded && commands.is_empty()
}

#[cfg(test)]
#[path = "../tests/fixtures/native.rs"]
mod native;

#[cfg(test)]
mod tests {
    use super::*;
    use native::image;

    const LINUX: &str = "linux-x86_64";
    const WINDOWS: &str = "windows-x86_64";
    const MAC: &str = "macos-aarch64";

    #[test]
    fn all_three_targets_validate_the_exact_bytes_copied() {
        for target in [LINUX, WINDOWS, MAC] {
            let layout = Layout::for_platform(target).unwrap();
            let mut bytes = image(target, false);
            bytes.resize(90_000, 123); // also verify the bytes after the header probe
            for name in [layout.program, layout.bridge, layout.decoder] {
                let mut output = Vec::new();
                let size = layout.copy_checked(name, bytes.as_slice(), &mut output).unwrap();
                assert_eq!(size, bytes.len() as u64);
                assert_eq!(output, bytes);
                for other in [LINUX, WINDOWS, MAC].into_iter().filter(|t| *t != target) {
                    assert!(layout.copy_checked(name, image(other, false).as_slice(), &mut io::sink()).is_err());
                }
            }
        }
    }

    #[test]
    fn apple_audio_must_work_without_the_build_hosts_package_manager() {
        let layout = Layout::for_platform(MAC).unwrap();
        for dependency in ["/opt/homebrew/lib/foo", "@rpath/codec.dylib", "/usr/lib/../local/m"] {
            let mut bytes = image(MAC, false);
            bytes[56..88].fill(0);
            bytes[56..56 + dependency.len()].copy_from_slice(dependency.as_bytes());
            assert!(layout.copy_checked(layout.decoder, bytes.as_slice(), &mut io::sink()).is_err());
        }
        for offset in [16, 20, 36, 40] {
            let mut bytes = image(MAC, false);
            bytes[offset..offset + 4].fill(0xff);
            assert!(layout.copy_checked(layout.decoder, bytes.as_slice(), &mut io::sink()).is_err());
        }
    }

    #[test]
    fn rejects_wrong_cpus_images_and_truncated_headers() {
        for (target, offset, value) in [
            (LINUX, 18, 183),     // EM_AARCH64
            (LINUX, 4, 1),        // ELF32
            (LINUX, 25, 0),       // missing entry point
            (WINDOWS, 132, 0x4c), // wrong COFF machine
            (WINDOWS, 63, 255),   // PE header outside the file
            (WINDOWS, 153, 1),    // PE32
            (MAC, 4, 7),          // CPU_TYPE_X86_64
            (MAC, 12, 6),         // MH_DYLIB
        ] {
            let layout = Layout::for_platform(target).unwrap();
            let mut bytes = image(target, false);
            let check = |data: &[u8]| layout.copy_checked(layout.program, data, &mut io::sink());
            assert!(check(&bytes[..24]).is_err());
            bytes[offset] = value;
            assert!(check(&bytes).is_err(), "{target} byte {offset}");
        }
    }

    #[test]
    fn decoder_licenses_must_be_present_and_nonempty() {
        let layout = Layout::for_platform(WINDOWS).unwrap();
        assert!(crate::layout::DECODER_NOTICES.contains(&"Licenses/vgmstream/Opus.txt"));
        for path in crate::layout::DECODER_NOTICES {
            assert!(layout.copy_checked(path, io::empty(), &mut io::sink()).is_err());
        }
        assert_eq!(layout.copy_checked("Assets/empty", io::empty(), &mut io::sink()).unwrap(), 0);
    }

    #[test]
    fn windows_requires_every_decoder_library_and_checks_the_dll_flag() {
        let layout = Layout::for_platform(WINDOWS).unwrap();
        let libraries = layout.decoder_libraries();
        assert_eq!(libraries.len(), 9);
        let mut files = [
            crate::layout::MANIFEST,
            layout.program,
            layout.bridge,
            layout.decoder,
            "LICENSE",
            "Licenses/THIRD-PARTY-NOTICES.txt",
            "Licenses/vgmstream/COPYING.txt",
            "Assets/Localization/English/strings.json",
            "Assets/PARAM/row",
            "Assets/SOUND/bank",
            "Assets/TAE/def",
            "Assets/Tauri/theme",
        ]
        .into_iter()
        .chain(libraries.iter().chain(crate::layout::DECODER_NOTICES).copied())
        .map(String::from)
        .collect::<std::collections::HashSet<_>>();
        layout.check(&files).unwrap();
        let exe = image(WINDOWS, false);
        let dll = image(WINDOWS, true);
        assert!(layout.copy_checked(layout.program, dll.as_slice(), &mut io::sink()).is_err());
        for &library in libraries {
            assert!(layout.copy_checked(library, exe.as_slice(), &mut io::sink()).is_err());
            layout.copy_checked(library, dll.as_slice(), &mut io::sink()).unwrap();
            files.remove(library);
            assert_eq!(layout.check(&files).unwrap_err().details.as_deref(), Some(library));
            files.insert(library.into());
        }
        for target in [LINUX, MAC] {
            assert!(Layout::for_platform(target).unwrap().decoder_libraries().is_empty());
        }
    }
}
