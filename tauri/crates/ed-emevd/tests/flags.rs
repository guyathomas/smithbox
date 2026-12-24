//! What the page says of event flags in Elden Ring, which has lists of those that it stores.

mod world;

use sb_containers::{dcx, DcxType};
use sb_contract::ProjectType;
use sb_io::SoulsFile;
use sb_process::event_flags::EventFlags;
use sb_scripts::emevd::{Emevd, Event, Game, Instruction, Parameter, RestBehaviorType};
use serde_json::{json, Value as Json};
use world::{World, MAP};

const STORED: i32 = 10_000_500;
const IGNORED: i32 = 11_000_500;

/// END IF Event Flag
fn end_if(target: u8, flag: i32) -> Instruction {
    Instruction::new(1003, 2, [&[0, 1, target, 0][..], &flag.to_le_bytes()].concat())
}

fn elden_ring() -> World {
    let lines = vec![
        end_if(0, STORED),
        end_if(0, IGNORED),
        // Another event's ID, and an offset from this one's
        end_if(1, IGNORED),
        end_if(2, IGNORED),
        end_if(0, IGNORED),
        end_if(0, 0),
    ];
    let parameter = Parameter { instruction_index: 4, target_start_byte: 4, byte_count: 4, ..Parameter::default() };
    let event =
        Event { instructions: lines, parameters: vec![parameter], ..Event::new(10_002_000, RestBehaviorType::Default) };
    let script = Emevd { events: vec![event], ..Emevd::new(Game::Sekiro) }.to_bytes().unwrap();
    let mut files = vec![(format!("game/{MAP}"), script.clone()), (format!("project/{MAP}"), script)];
    for (name, list) in
        [("legacymap", "0,m10_00_00_00,0"), ("openmap", ""), ("legacymap_dlc02", ""), ("openmap_dlc02", "")]
    {
        let list = dcx::compress(list.as_bytes(), DcxType::DcxDflt10000_44_9).unwrap();
        files.push((format!("game/event/eventflag/{name}.eventflagalloclist.dcx"), list));
    }
    let world = World::of(ProjectType::ER, &files);
    world.open("m10_00_00_00");
    world.show("10002000");
    world
}

#[test]
fn flags_have_their_range_and_those_that_the_game_ignores_a_warning() {
    let world = elden_ring();
    let flags = world.host.read_project(world.id, |project| project.parts.get::<EventFlags>().cloned()).unwrap();
    flags.read_allocation().unwrap();
    let script = world.script();
    let flag = |at: usize| {
        let line = &script["lines"][at];
        let of_view = line["args"][3]["refers"].clone();
        let arg = world.call("emevd/line", json!({ "line": line["line"] }))["args"][3].clone();
        assert_eq!(arg["refers"], of_view);
        (arg["refers"].as_str().unwrap().to_owned(), arg["warning"].clone())
    };
    let (refers, warning) = flag(0);
    assert!(refers.starts_with("Event flag: Map m10_00_00_00 (legacy map)"), "{refers}");
    assert_eq!(warning, Json::Null);
    let (refers, warning) = flag(1);
    assert!(refers.starts_with("Event flag: Not stored by the game: Map m11_00_00_00"), "{refers}");
    let warning = warning.as_str().unwrap().to_owned();
    assert!(warning.starts_with("Not stored by the game: Map m11_00_00_00"), "{warning}");
    // Those that aren't flags, one that a parameter sets, and none
    for at in 2..=5 {
        let (refers, warning) = flag(at);
        assert!(!refers.contains("Map m11"), "{at}: {refers}");
        assert_eq!(warning, Json::Null, "{at}");
    }
}
