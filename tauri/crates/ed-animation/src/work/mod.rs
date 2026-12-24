//! The files that keep the work on the clips of a character: `.smithbox/Animations/<set>/` of the project. Save writes them, and
//! export puts the work into the anibnds and leaves them, so that the keys can be edited and exported again.
//!
//! - `Work.json`: the clips with work and the deleted ones. See [`Manifest`].
//! - `<clip>.base.bin`: the frames that the keys are on. See [`base`].
//! - `<clip>.keys.json`: the keys by bone name, in layers. See [`keys`].
//!
//! The C# program reads and writes the same files.

mod base;
mod keys;
mod manifest;

use sb_contract::Result;
use sb_io::Error;
use sb_project::vfs::VfsPath;

pub use base::{read_base, write_base};
pub use keys::{read_keys, write_keys};
pub use manifest::{Manifest, ManifestClip, ManifestImport};

/// The files of a set of animations. Characters that share a set share its work.
#[derive(Debug, Clone)]
pub struct WorkFolder(VfsPath);

impl WorkFolder {
    pub fn new(set: &str) -> Result<Self> {
        Ok(Self(VfsPath::new("/.smithbox/Animations")?.join(&one_name(set)?)?))
    }

    pub fn path(&self) -> &VfsPath {
        &self.0
    }

    pub fn manifest(&self) -> Result<VfsPath> {
        self.0.join("Work.json")
    }

    pub fn base(&self, clip: &str) -> Result<VfsPath> {
        self.0.join(&(one_name(clip)? + ".base.bin"))
    }

    pub fn keys(&self, clip: &str) -> Result<VfsPath> {
        self.0.join(&(one_name(clip)? + ".keys.json"))
    }
}

/// A manifest could say anything, and the name goes into a path.
fn one_name(name: &str) -> Result<String> {
    if name.is_empty() || name.contains(['/', '\\', ':']) || name == ".." {
        return Err(Error::invalid_data(format!("\"{name}\" isn't the name of a clip.")).into());
    }
    Ok(name.to_owned())
}
