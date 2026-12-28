use crate::catalog::{Offer, Release};
use sb_contract::{AppError, Result};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut text = String::with_capacity(2 * bytes.len());
    for byte in bytes {
        write!(&mut text, "{byte:02x}").expect("writing to a String");
    }
    text
}

/// Only the desktop program installs a source. A headless HTTP client has no
/// access to the network or the file picker through the updater.
pub trait Source: Send + Sync {
    fn latest(&self) -> Result<Release>;
    fn asset(&self, id: u64) -> Result<Box<dyn Read>>;
}

/// Copies a complete, newly confirmed release to temporary storage. No path
/// from the server or the page is used as a file name.
pub fn verified(
    source: &dyn Source,
    offer: &Offer,
    output: &mut impl Write,
    mut progress: impl FnMut(u64, u64) -> Result<()>,
) -> Result<()> {
    let release = source.latest()?;
    let asset = release.resolve(offer)?;
    progress(0, asset.size)?;
    let mut reader = source.asset(asset.id)?;
    let mut hash = Sha256::new();
    let mut total = 0;
    let mut buf = vec![0; 128 * 1024];
    loop {
        let len = reader.read(&mut buf)?;
        if len == 0 {
            break;
        }
        total += len as u64;
        if total > asset.size {
            return Err(AppError::invalid("The package exceeds the size published on GitHub."));
        }
        hash.update(&buf[..len]);
        output.write_all(&buf[..len])?;
        progress(total, asset.size)?;
    }
    if asset.size != total || hex(&hash.finalize()) != offer.checksum {
        return Err(AppError::invalid("The package is incomplete or its SHA-256 checksum differs from the release."));
    }
    output.flush()?;
    Ok(())
}
