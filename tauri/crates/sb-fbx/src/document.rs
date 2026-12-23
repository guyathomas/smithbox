//! An FBX file as its tree of nodes.

use crate::node::FbxNode;
use crate::{ascii, binary};
use sb_io::Result;

/// How deep nodes may be nested. Files have fewer than ten levels.
pub(crate) const MAX_DEPTH: usize = 512;

/// An FBX file as its nodes. Binary files (6.x to 7.7) and ASCII files (6.x and 7.x) can be read, binary ones written.
#[derive(Debug, Clone, PartialEq)]
pub struct FbxDocument {
    /// 7400 stands for 7.4. Binary files have 64-bit offsets from 7500 on.
    pub version: i32,
    /// The document was read from a binary file.
    pub is_binary: bool,
    pub nodes: Vec<FbxNode>,
    /// The first 16 bytes after the nodes of a binary file, which the FBX SDK makes up for each file. Without them,
    /// the usual ones are written.
    pub footer_id: Option<[u8; 16]>,
    /// How many nodes of a binary file have an end marker where none is usual, or none where one is. They are read
    /// correctly, but not written back byte for byte.
    pub unusual_end_markers: usize,
}

/// An empty document of version 7.4, which every program since 2014 reads.
impl Default for FbxDocument {
    fn default() -> Self {
        Self { version: 7400, is_binary: false, nodes: Vec::new(), footer_id: None, unusual_end_markers: 0 }
    }
}

impl FbxDocument {
    /// Reads a binary or an ASCII file.
    pub fn from_bytes(data: &[u8]) -> Result<Self> {
        if binary::has_magic(data) {
            binary::read(data)
        } else {
            ascii::read(data)
        }
    }

    /// The document as a binary file of its version.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        self.to_bytes_as(self.version)
    }

    /// The document as a binary file of another version. The nodes stay as they are.
    pub fn to_bytes_as(&self, version: i32) -> Result<Vec<u8>> {
        binary::write(self, version)
    }

    /// The first top-level node with this name.
    pub fn find(&self, name: &str) -> Option<&FbxNode> {
        self.nodes.iter().find(|n| n.name == name)
    }
}
