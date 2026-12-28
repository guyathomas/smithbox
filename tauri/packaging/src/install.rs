//! Save the download to a private file, verify the entire archive, then
//! publish it in a new folder beside any earlier installations.
use super::{
    catalog::{platform, Offer},
    download::{verified, Source},
    layout::{safe, Layout, Manifest, MANIFEST},
    PRODUCT,
};
use sb_contract::{AppError, Result};
use std::{
    collections::HashSet,
    io::{Read, Seek},
    path::{Path, PathBuf},
};
use zip::{result::ZipError, ZipArchive};

mod stage;

const MAX_EXPANDED: u64 = 8 * 1024 * 1024 * 1024;
const MAX_FILES: usize = 100_000;

pub fn install(
    source: &dyn Source,
    offer: &Offer,
    parent: &Path,
    progress: impl FnMut(f32) -> Result<()>,
) -> Result<PathBuf> {
    install_with_check(source, offer, parent, progress, || Ok(()))
}

pub(crate) fn install_with_check(
    source: &dyn Source,
    offer: &Offer,
    parent: &Path,
    mut progress: impl FnMut(f32) -> Result<()>,
    mut check_cancelled: impl FnMut() -> Result<()>,
) -> Result<PathBuf> {
    if !parent.is_absolute() || !parent.is_dir() {
        return Err(AppError::invalid("Choose an existing folder for the new installation."));
    }
    let pinned = parent.canonicalize()?;
    let selected = stage::directory(&pinned)?;
    let unchanged = || {
        if parent.canonicalize()? != pinned || stage::directory(&pinned)? != selected {
            return Err(AppError::conflict("The selected folder changed during installation."));
        }
        Ok(())
    };
    let mut file = tempfile::tempfile_in(&pinned)?;
    verified(source, offer, &mut file, |done, total| progress(0.65 * done as f32 / total as f32))?;
    unchanged()?;
    file.rewind()?;
    let destination = extract(
        file,
        &pinned,
        &platform(),
        &offer.tag,
        |done, total| progress(0.65 + 0.35 * done as f32 / total as f32),
        || {
            unchanged()?;
            check_cancelled()
        },
    )?;
    Ok(parent.join(destination.file_name().expect("a release folder")))
}

pub(crate) fn zip_error(e: ZipError) -> AppError {
    AppError::invalid("The portable ZIP archive is invalid.").with_details(e.to_string())
}

fn invalid(path: &str) -> AppError {
    AppError::invalid("The ZIP archive contains an unsafe or unexpected entry.").with_details(path)
}

pub(crate) fn extract(
    file: impl Read + Seek,
    parent: &Path,
    target: &str,
    tag: &str,
    mut progress: impl FnMut(usize, usize) -> Result<()>,
    before_publish: impl FnMut() -> Result<()>,
) -> Result<PathBuf> {
    let layout = Layout::for_platform(target)?;
    let mut archive = ZipArchive::new(file).map_err(zip_error)?;
    if archive.len() > MAX_FILES
        || archive.has_duplicate_names()
        || archive.decompressed_size().is_none_or(|size| size > u128::from(MAX_EXPANDED))
        || archive.has_overlapping_entries().map_err(zip_error)?
    {
        return Err(AppError::invalid("The release archive is too large or contains overlapping or duplicate files."));
    }
    let count = archive.len();
    let mut files = HashSet::new();
    let mut unique = HashSet::new();
    let prefix = format!("{PRODUCT}/");
    let mut stage = stage::Stage::new(parent)?;
    let mut manifest = Vec::new();
    let mut total = 0;
    for index in 0..count {
        progress(index, count)?;
        let mut entry = archive.by_index(index).map_err(zip_error)?;
        let name = entry.name().map_err(zip_error)?.into_owned();
        if entry.encrypted() || entry.is_symlink() || entry.enclosed_name().is_none() {
            return Err(invalid(&name));
        }
        let path = name.strip_prefix(&prefix).ok_or_else(|| invalid(&name))?;
        if entry.is_dir() {
            if !path.is_empty() && !safe(path.trim_end_matches('/')) {
                return Err(invalid(&name));
            }
            continue;
        }
        if !safe(path) || !layout.accepts(path) || !unique.insert(path.to_lowercase()) {
            return Err(invalid(&name));
        }
        let size = entry.size();
        if size > MAX_EXPANDED - total || (path == MANIFEST && size > 4096) {
            return Err(invalid(path));
        }
        total += size;
        stage.write(path, |dest| {
            // The declared size is not a license for the decoder to write more.
            let mut input = entry.by_ref().take(size + 1);
            let written = if path == MANIFEST {
                // Parse the bounded bytes from the verified archive. Never reopen
                // a path in the staging directory to choose the destination.
                input.read_to_end(&mut manifest)?;
                layout.copy_checked(path, manifest.as_slice(), dest)?
            } else {
                layout.copy_checked(path, input, dest)?
            };
            if written != size {
                return Err(invalid(path));
            }
            #[cfg(unix)]
            if layout.executable(path) {
                use std::os::unix::fs::PermissionsExt;
                dest.set_permissions(std::fs::Permissions::from_mode(0o755))?;
            }
            Ok(())
        })?;
        files.insert(path.to_owned());
    }
    layout.check(&files)?;
    progress(count, count)?;
    let manifest: Manifest = serde_json::from_slice(&manifest)
        .map_err(|e| AppError::invalid("Invalid release manifest.").with_details(e.to_string()))?;
    manifest.validate(target, tag)?;
    let destination = parent.join(format!("{PRODUCT}-{}", manifest.version));
    // Publication happens on the same volume, only after the checksum, all
    // files, the manifest and the last cancellation check have succeeded.
    stage.publish(&destination, before_publish)?;
    Ok(destination)
}
