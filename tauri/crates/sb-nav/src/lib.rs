//! Navigation files: where the navmeshes of a map are and how they connect (NVA, NVVA, NVC), and the older games' own
//! navmeshes and graphs (NVM, MCP and MCG in DeS and DS1, NGP in DS2).

mod map_fields;
pub mod mcg;
pub mod mcp;
pub mod ngp;
pub mod nva;
pub mod nvc;
pub mod nvm;
mod util;

pub use mcg::Mcg;
pub use mcp::Mcp;
pub use ngp::Ngp;
pub use nva::Nva;
pub use nvc::Nvc;
pub use nvm::Nvm;
