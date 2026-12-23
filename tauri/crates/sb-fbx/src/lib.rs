//! FBX files, binary and ASCII. [`FbxDocument`] is a file as its tree of nodes.

mod ascii;
mod binary;
mod document;
mod dotnet;
mod node;
mod zlib;

pub use document::FbxDocument;
pub use node::{FbxNode, FbxProperty, FbxValue};
