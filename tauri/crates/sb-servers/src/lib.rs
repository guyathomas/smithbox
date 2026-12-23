//! The servers other programs reach Smithbox by.

pub mod mcp_host;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("sb-servers/mcp_host", mcp_host::register);
}
