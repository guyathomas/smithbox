//! BC7: 8-bit RGBA.

use super::Block;

/// Decodes a block as DirectXTex does.
pub fn decode(_block: &[u8; 16]) -> Block<u8> {
    todo!("bc7")
}

/// Encodes blocks, on all processor cores.
pub fn encode(_blocks: &[Block<u8>]) -> Vec<[u8; 16]> {
    todo!("bc7")
}
