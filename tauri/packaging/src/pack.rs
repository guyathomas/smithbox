//! Reproducible portable folders, with the native audio decoder for the target.
use crate::{
    catalog::{archive_name, MAX_DOWNLOAD},
    download::hex,
    install::zip_error,
    layout::{safe, Layout, Manifest, MANIFEST},
    PRODUCT,
};
use sb_contract::{AppError, Result};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, Cursor, Read, Seek, Write},
    path::{Path, PathBuf},
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

/// GitHub's published SHA-256 digests for vgmstream r2168. The Windows
/// archive also provides the DLLs, which must match the decoder.
fn decoder_digest(platform: &str) -> Result<&'static str> {
    match platform {
        "windows-x86_64" => Ok("692d45070852a35c1fa42726aa3c9de528e44eec925d37d99b1074256b99a229"),
        "linux-x86_64" => Ok("2dfdfddda68e0e36e62f20dc050a4e45f4bc3318c7efeadf8a063df646d57c84"),
        _ => Err(AppError::unsupported("Unknown vgmstream release target.")),
    }
}

pub struct Package<'a> {
    /// The root of the Smithbox source checkout, containing src/ and tauri/.
    pub checkout: &'a Path,
    /// The profile folder or cross-target profile folder.
    pub binaries: &'a Path,
    /// The original Windows/Linux vgmstream ZIP, or the locally built arm64
    /// executable from build-decoder.sh for macOS.
    pub decoder: &'a Path,
    pub platform: &'a str,
}

fn output_folder(output: &Path, checkout: &Path) -> Result<PathBuf> {
    fs::create_dir_all(output)?;
    let folder = output.canonicalize()?;
    for input in
        ["src/Smithbox.Data/Assets", "src/Smithbox.Data/Licenses", "tauri/assets", "tauri/packaging/decoder-licenses"]
    {
        if folder.starts_with(checkout.join(input).canonicalize()?) {
            return Err(AppError::invalid("Choose an output folder outside the assets and licenses."));
        }
    }
    Ok(folder)
}

impl Package<'_> {
    pub fn publish(&self, output: &Path) -> Result<PathBuf> {
        let layout = Layout::for_platform(self.platform)?;
        let decoder = if self.platform == "macos-aarch64" {
            // The upstream Mac ZIP links Homebrew libraries by absolute path.
            // This binary is built from pinned sources like the two Rust executables.
            None
        } else {
            let mut bytes = Vec::new();
            File::open(self.decoder)?.take(16 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
            if hex(&Sha256::digest(&bytes)) != decoder_digest(self.platform)? {
                return Err(AppError::invalid("Provide the original vgmstream r2168 ZIP for the chosen target."));
            }
            Some(bytes)
        };
        let output = output_folder(output, self.checkout)?;
        let destination = output.join(archive_name(self.platform));
        if destination.try_exists()? {
            return Err(AppError::conflict("This package already exists. Choose another output folder."));
        }
        let mut temp = tempfile::NamedTempFile::new_in(&output)?;
        let mut archive = Builder::new(&mut temp, layout);
        let extension = if self.platform.starts_with("windows-") { ".exe" } else { "" };
        for (from, to) in [("smithbox", archive.layout.program), ("smithbox-mcp", archive.layout.bridge)] {
            archive.file(&self.binaries.join(format!("{from}{extension}")), to)?;
        }
        archive.file(&self.checkout.join("LICENSE"), "LICENSE")?;
        let data = self.checkout.join("src/Smithbox.Data");
        archive.directory(&data.join("Licenses"), "Licenses")?;
        let packaging = self.checkout.join("tauri/packaging");
        archive.directory(&packaging.join("decoder-licenses"), "Licenses/vgmstream")?;
        archive.file(&packaging.join("decoder-sources.txt"), "Licenses/vgmstream/decoder-sources.txt")?;
        archive.directory(&data.join("Assets"), "Assets")?;
        archive.directory(&self.checkout.join("tauri/assets"), "Assets/Tauri")?;
        if let Some(bytes) = decoder {
            archive.audio(&bytes)?;
        } else {
            archive.file(self.decoder, archive.layout.decoder)?;
        }
        archive.finish(self.platform)?;
        if temp.as_file().metadata()?.len() > MAX_DOWNLOAD {
            return Err(AppError::invalid("The package is larger than the updater supports."));
        }
        temp.as_file().sync_all()?;
        temp.persist_noclobber(&destination).map_err(|e| e.error)?;
        Ok(destination)
    }
}

struct Builder<W: Write + Seek> {
    zip: ZipWriter<W>,
    layout: Layout,
    paths: HashSet<String>,
    folded: HashSet<String>,
}

impl<W: Write + Seek> Builder<W> {
    fn new(output: W, layout: Layout) -> Self {
        Self { zip: ZipWriter::new(output), layout, paths: HashSet::new(), folded: HashSet::new() }
    }

    fn entry(&mut self, path: &str, mut source: impl Read) -> Result<()> {
        if !safe(path) || !self.layout.accepts(path) || !self.folded.insert(path.to_lowercase()) {
            return Err(AppError::invalid("Invalid or repeated path in package.").with_details(path));
        }
        self.paths.insert(path.to_owned());
        let mode = if self.layout.executable(path) { 0o755 } else { 0o644 };
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(5))
            .unix_permissions(mode);
        self.zip.start_file(format!("{PRODUCT}/{path}"), options).map_err(zip_error)?;
        self.layout.copy_checked(path, &mut source, &mut self.zip)?;
        Ok(())
    }

    fn file(&mut self, source: &Path, path: &str) -> Result<()> {
        if !source.symlink_metadata()?.is_file() {
            return Err(AppError::invalid("Expected a regular file.").with_details(path));
        }
        self.entry(path, File::open(source)?)
    }

    fn directory(&mut self, source: &Path, path: &str) -> Result<()> {
        if !source.symlink_metadata()?.is_dir() {
            return Err(AppError::invalid("Expected an asset folder.").with_details(path));
        }
        let mut entries = fs::read_dir(source)?.collect::<io::Result<Vec<_>>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let name =
                entry.file_name().into_string().map_err(|_| AppError::invalid("Invalid file name in the release."))?;
            if matches!(name.as_str(), ".DS_Store" | "Thumbs.db" | ".git") {
                continue;
            }
            let path = format!("{path}/{name}");
            if entry.file_type()?.is_dir() {
                self.directory(&entry.path(), &path)?;
            } else {
                self.file(&entry.path(), &path)?;
            }
        }
        Ok(())
    }

    fn audio(&mut self, bytes: &[u8]) -> Result<()> {
        let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(zip_error)?;
        for i in 0..archive.len() {
            let entry = archive.by_index(i).map_err(zip_error)?;
            let name = entry.name().map_err(zip_error)?.into_owned();
            let path = format!("vgmstream/{name}");
            if self.layout.decoder == path || name.ends_with(".dll") {
                self.entry(&path, entry)?;
            }
        }
        Ok(())
    }

    fn finish(mut self, platform: &str) -> Result<()> {
        let manifest =
            serde_json::to_vec_pretty(&Manifest::new(platform)).map_err(|e| AppError::internal(e.to_string()))?;
        self.entry(MANIFEST, manifest.as_slice())?;
        self.layout.check(&self.paths)?;
        self.zip.finish().map_err(zip_error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn native_verification_checks_both_test_results_and_native_paths() {
        let temp = tempfile::tempdir().unwrap();
        let result = std::process::Command::new("bash")
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .arg("tests/verify-native.sh")
            .arg(temp.path())
            .output()
            .unwrap();
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    }

    /// Check the real ZIP against the desktop installer, including case, sizes,
    /// native executable permissions and the release version. No code in the ZIP runs.
    #[test]
    #[ignore = "set SMITHBOX_PACKAGE to an archive produced by smithbox-package"]
    fn installs_packaged_release() {
        let path = PathBuf::from(std::env::var_os("SMITHBOX_PACKAGE").expect("path to the release ZIP"));
        let name = path.file_name().unwrap().to_str().unwrap();
        let target =
            name.strip_prefix(&format!("{PRODUCT}-")).unwrap().strip_suffix(crate::catalog::PACKAGE_SUFFIX).unwrap();
        let layout = Layout::for_platform(target).unwrap();
        let source = File::open(&path).unwrap();
        assert!(source.metadata().unwrap().len() <= MAX_DOWNLOAD);
        let temp = tempfile::tempdir().unwrap();
        let parent = match std::env::var_os("SMITHBOX_VERIFY_OUTPUT") {
            // The native release check decodes an FSB with this exact copy after the test passes.
            Some(directory) => {
                let path = PathBuf::from(directory);
                fs::create_dir(&path).expect("a new folder for the extracted program");
                path
            }
            None => temp.path().to_owned(),
        };
        let folder =
            crate::install::extract(source, &parent, target, crate::VERSION, |_, _| Ok(()), || Ok(())).unwrap();
        assert_eq!(
            fs::read(folder.join("Licenses/vgmstream/decoder-sources.txt")).unwrap(),
            include_bytes!("../decoder-sources.txt")
        );
        for binary in [layout.program, layout.bridge, layout.decoder] {
            let metadata = folder.join(binary).metadata().unwrap();
            assert!(metadata.len() > 0);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(metadata.permissions().mode() & 0o777, 0o755);
            }
        }
        for (from, to) in [
            ("../../src/Smithbox.Data/Assets", "Assets"),
            ("../../src/Smithbox.Data/Licenses", "Licenses"),
            ("../assets", "Assets/Tauri"),
            ("decoder-licenses", "Licenses/vgmstream"),
        ] {
            compare_contents(&Path::new(env!("CARGO_MANIFEST_DIR")).join(from), &folder.join(to));
        }
    }

    fn compare_contents(source: &Path, installed: &Path) {
        for entry in fs::read_dir(source).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name();
            if matches!(name.to_str(), Some(".DS_Store" | "Thumbs.db" | ".git")) {
                continue;
            }
            let file = installed.join(name);
            if entry.file_type().unwrap().is_dir() {
                compare_contents(&entry.path(), &file);
            } else {
                let bytes = fs::read(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
                assert!(bytes == fs::read(entry.path()).unwrap(), "mismatch in {}", file.display());
            }
        }
    }

    #[test]
    fn output_cannot_include_its_own_archive() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let inputs = [
            "src/Smithbox.Data/Assets",
            "src/Smithbox.Data/Licenses",
            "tauri/assets",
            "tauri/packaging/decoder-licenses",
        ];
        for path in inputs {
            fs::create_dir_all(root.join(path)).unwrap();
        }
        assert!(output_folder(&root.join("target/packages"), root).is_ok());
        for path in inputs {
            assert!(output_folder(&root.join(path).join("build"), root).is_err());
        }
        #[cfg(unix)]
        {
            let link = root.join("output");
            std::os::unix::fs::symlink(root.join(inputs[1]), &link).unwrap();
            assert!(output_folder(&link, root).is_err());
        }
    }
}
