//! The desktop executable is self-contained except for the listed assets,
//! the optional Oodle libraries supplied by the user, and the audio decoder.
//! No DLLs from the original .NET runtime are installed.
use super::{binary::Format, catalog::version, PRODUCT, VERSION};
use sb_contract::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MANIFEST: &str = "smithbox-tauri.json";
const FORMAT: u32 = 1;

pub const DECODER_NOTICES: &[&str] = &[
    "Licenses/vgmstream/decoder-sources.txt",
    "Licenses/vgmstream/CELT.txt",
    "Licenses/vgmstream/GPL-2.0.txt",
    "Licenses/vgmstream/LGPL-2.1.txt",
    "Licenses/vgmstream/Ogg.txt",
    "Licenses/vgmstream/Opus.txt",
    "Licenses/vgmstream/Speex.txt",
    "Licenses/vgmstream/Vorbis.txt",
    "Licenses/vgmstream/mpg123.txt",
];

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Manifest {
    format: u32,
    product: String,
    pub version: String,
    pub platform: String,
}

impl Manifest {
    pub fn new(platform: &str) -> Self {
        Self { format: FORMAT, product: PRODUCT.into(), version: VERSION.into(), platform: platform.into() }
    }

    pub(crate) fn validate(&self, platform: &str, tag: &str) -> Result<()> {
        if self.product != PRODUCT
            || self.format != FORMAT
            || self.platform != platform
            || !self.version.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            || self.version.len() > 48
            || version(&self.version).is_none()
            || version(&self.version) != version(tag)
        {
            return Err(AppError::invalid("This archive does not match the selected Smithbox-Tauri release."));
        }
        Ok(())
    }
}

pub struct Layout {
    pub(crate) format: Format,
    pub program: &'static str,
    pub bridge: &'static str,
    pub decoder: &'static str,
}

impl Layout {
    pub fn for_platform(platform: &str) -> Result<Self> {
        match platform {
            "windows-x86_64" => Ok(Self {
                format: Format::PeX64,
                program: "Smithbox.exe",
                bridge: "Smithbox.Mcp.exe",
                decoder: "vgmstream/vgmstream-cli.exe",
            }),
            "linux-x86_64" | "macos-aarch64" => {
                let format = if platform == "linux-x86_64" { Format::ElfX64 } else { Format::MachArm64 };
                Ok(Self { format, program: "Smithbox", bridge: "Smithbox.Mcp", decoder: "vgmstream/vgmstream-cli" })
            }
            _ => Err(AppError::unsupported("There is no packaged decoder for this platform.").with_details(platform)),
        }
    }

    /// The DLLs supplied with the pinned vgmstream r2168 Windows build.
    pub fn decoder_libraries(&self) -> &'static [&'static str] {
        match self.format {
            Format::PeX64 => &[
                "vgmstream/avcodec-vgmstream-63.dll",
                "vgmstream/avformat-vgmstream-63.dll",
                "vgmstream/avutil-vgmstream-61.dll",
                "vgmstream/libcelt-0061.dll",
                "vgmstream/libcelt-0110.dll",
                "vgmstream/libmpg123-0.dll",
                "vgmstream/libspeex-1.dll",
                "vgmstream/libvorbis.dll",
                "vgmstream/swresample-vgmstream-7.dll",
            ],
            Format::ElfX64 | Format::MachArm64 => &[],
        }
    }

    pub fn executable(&self, name: &str) -> bool {
        [self.program, self.bridge, self.decoder].contains(&name)
    }

    pub(crate) fn accepts(&self, name: &str) -> bool {
        self.executable(name)
            || matches!(name, MANIFEST | "LICENSE")
            || ["Assets/", "Licenses/", "vgmstream/"].iter().any(|prefix| name.starts_with(prefix))
    }

    /// Check exact case even on platforms with case-insensitive paths.
    pub(crate) fn check(&self, files: &HashSet<String>) -> Result<()> {
        for path in [
            MANIFEST,
            self.program,
            self.bridge,
            self.decoder,
            "LICENSE",
            "Licenses/THIRD-PARTY-NOTICES.txt",
            "Licenses/vgmstream/COPYING.txt",
        ] {
            if !files.contains(path) {
                return Err(missing(path));
            }
        }
        for &path in self.decoder_libraries().iter().chain(DECODER_NOTICES) {
            if !files.contains(path) {
                return Err(missing(path));
            }
        }
        for group in ["Assets/Localization/English/", "Assets/PARAM/", "Assets/SOUND/", "Assets/TAE/", "Assets/Tauri/"]
        {
            if !files.iter().any(|path| path.starts_with(group)) {
                return Err(missing(group));
            }
        }
        Ok(())
    }
}

fn missing(path: &str) -> AppError {
    AppError::invalid("The portable package is missing a required file or folder.").with_details(path)
}

// Check Windows path rules on every platform, including a Linux build host.
// Reject drive prefixes, alternate streams and disguised device paths.
pub(crate) fn safe(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 1024
        && name.split('/').all(|part| {
            if part.is_empty()
                || part.len() > 255
                || part.ends_with([' ', '.'])
                || part.contains(['\\', ':', '<', '>', '"', '|', '?', '*'])
                || part.chars().any(char::is_control)
            {
                return false;
            }
            let stem = part.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
            !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
                && !["COM", "LPT"].iter().any(|prefix| {
                    stem.strip_prefix(prefix).is_some_and(|s| {
                        s.chars().count() == 1
                            && s.starts_with(['0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³'])
                    })
                })
        })
}
