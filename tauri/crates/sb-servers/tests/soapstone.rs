#[path = "soapstone/client.rs"]
mod client;
#[path = "soapstone/objects.rs"]
mod objects;
#[path = "soapstone/parameters.rs"]
mod parameters;
use sb_servers::soapstone;
#[allow(dead_code)]
mod support;

use client::Client;
use serde_json::{json, Value};
use soapstone::proto::{internal::*, *};
use support::{wait_until, World};

fn register(r: &mut sb_contract::Registry) {
    r.module("sb-servers/soapstone", soapstone::register);
}

fn status(world: &World) -> Value {
    world.call("soapstone/status", Value::Null).unwrap()
}
fn enable(world: &World, on: bool) {
    world.call("soapstone/enable", json!(on)).unwrap();
    wait_until("Soapstone listener", || status(world)["running"] == on);
}
fn client(world: &World) -> Client {
    soapstone::start_on(&world.host, 0);
    enable(world, true);
    Client::new(status(world)["port"].as_u64().unwrap() as u16)
}
#[test]
fn only_explicit_local_opt_in_serves_and_a_failed_bind_can_be_retried() {
    let world = World::without_server(register);
    let occupied = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = occupied.local_addr().unwrap().port();
    soapstone::start_on(&world.host, port);
    let initial = status(&world);
    assert_eq!(initial, json!({"enabled":false,"running":false,"port":port,"error":null}));
    world.call("soapstone/enable", json!(true)).unwrap();
    wait_until("error from occupied port", || status(&world)["error"].is_string());
    assert_eq!(status(&world)["running"], false);
    drop(occupied);
    enable(&world, true);
    let c = Client::new(port);
    let opened: ServerInfoResponse = c.call("GetServerInfo", ServerInfoRequest {});
    assert_eq!(opened.id, "Smithbox");
    assert_eq!(opened.version, "3.0.0");
    assert!(opened.resources.is_empty());
    assert_eq!(c.send("GetServerInfo", ServerInfoRequest {}, true).0, "7");
    let edit: SetParamCellResponse = c.call("SetParamCell", SetParamCellRequest::default());
    assert!(!edit.success);
    sb_settings::save_changed(&world.host.shared).unwrap();
    let file = world.folder.0.join("app/Configuration/Startup.json");
    let data: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(data["System_Allow_Soapstone_Clients"], true);
    enable(&world, false);
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
    sb_settings::save_changed(&world.host.shared).unwrap();
    let data: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(data["System_Allow_Soapstone_Clients"], false);
}
