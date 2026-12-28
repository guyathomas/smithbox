//! The servers other programs reach Smithbox by.

pub mod mcp_host;
pub mod soapstone;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("sb-servers/mcp_host", mcp_host::register);
    r.module("sb-servers/mcp-tools-scene", mcp_host::scene::register);
    r.module("sb-servers/soapstone", soapstone::register);
    r.module("sb-servers/mcp-tools-data", mcp_host::data::register);
    r.module("sb-servers/mcp-tools-scripts", mcp_host::scripts::register);
}
