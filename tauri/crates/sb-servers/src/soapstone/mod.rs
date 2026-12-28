//! Soapstone V1. Other local Souls tools can inspect the open project,
//! select an object in an editor, or apply undoable parameter edits.
mod objects;
mod params;
pub mod proto;
mod rpc;
mod server;

pub use server::{start, start_on, SoapstoneStatus};

use proto::{internal::*, *};
use sb_contract::{Project, Registry};

pub fn register(r: &mut Registry) {
    r.app_query("soapstone/status", server::status);
    r.app_edit("soapstone/enable", server::enable);
}

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("sb-servers/soapstone", register)
}
