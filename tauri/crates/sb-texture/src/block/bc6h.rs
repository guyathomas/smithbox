//! BC6H: half floats without alpha.

use super::Block;

/// Decodes a block as DirectXTex does. Alpha is 1.
pub fn decode(_block: &[u8; 16], _signed: bool) -> Block<f32> {
    todo!("bc6h")
}

/// Encodes blocks, on all processor cores. Alpha is ignored.
pub fn encode(_blocks: &[Block<f32>], _signed: bool) -> Vec<[u8; 16]> {
    todo!("bc6h")
}
