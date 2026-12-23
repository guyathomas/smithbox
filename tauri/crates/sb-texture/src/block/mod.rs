//! Block compression: 4 x 4 pixels at a time.

pub mod bc6h;
pub mod bc7;
mod bptc;
mod fit;

/// The 16 pixels of a block, row by row, as RGBA.
pub type Block<T> = [[T; 4]; 16];
