mod common;

use std::fs;
use std::path::Path;
use std::sync::Arc;

use common::{offsets, until, Program};
use flate2::read::GzDecoder;
use sb_containers::{dcx, DcxType};
use sb_contract::{assert_bindings, Decoration, ProjectType};
use sb_core::reference_helpers::{decorations, Link};
use sb_fields::Value as FieldValue;
use sb_process::event_flags::{BitOrder, EventFlagAllocation, EventFlagLayout, EventFlags, Validity};
use sb_process::game_link::testing::{FakeProcess, FakeProgram, ProcessCall};
use sb_process::game_link::GameLinkOffsets;
use sb_project::project_model::AliasType;
use sb_settings::settings::Localization;
use sb_settings::Assets;
use serde::Deserialize;
use serde_json::{json, Value};
use ProjectType::{AC6, BB, DS1R, DS2S, DS3, ER, NR, SDT};

#[test]
fn bindings_are_current() {
    assert_bindings("sb-process/event_flags", sb_process::event_flags::register);
}

// ---------------------------------------------------------------- What C# says

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    lists: Vec<String>,
    blocks: Vec<i64>,
    flags: Vec<FlagFixture>,
    layouts: Vec<LayoutFixture>,
}

/// The ID, then what is said of it.
type FlagFixture = (i64, String, String, Option<String>, Option<String>, String);

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LayoutFixture {
    is_byte: bool,
    per_chunk: u32,
    bytes: usize,
    source: Vec<(i64, u64, i64)>,
    size: usize,
    chunks: Vec<(i64, usize, u64, usize)>,
    regions: Vec<(u64, usize, usize)>,
    located: Vec<Vec<i64>>,
    places: Vec<(usize, usize, i64)>,
}

fn fixture() -> Fixture {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/event_flags.json.gz");
    serde_json::from_reader(GzDecoder::new(fs::File::open(path).unwrap())).unwrap()
}

fn tile_table() -> Vec<u8> {
    fs::read(Assets::path("EVENTFLAG").join("ER/Tile Table.json")).unwrap()
}

fn english() -> Arc<Localization> {
    let shared = sb_contract::Shared::default();
    sb_settings::localization::select_language(&shared, "English");
    shared.get::<Localization>()
}

#[test]
fn the_flags_that_elden_ring_stores_are_those_of_csharp() {
    let fixture = fixture();
    let allocation = EventFlagAllocation::new(&fixture.lists, &tile_table()).unwrap();
    assert_eq!(allocation.block_count(), fixture.blocks.len());
    for block in fixture.blocks {
        assert!(allocation.is_stored(block * 1000 + 1), "{block}");
    }
    let words = english();
    for (flag, validity, range, usage, reason, tooltip) in fixture.flags {
        let info = allocation.describe(flag, &words);
        let expected = match validity.as_str() {
            "Valid" => Validity::Stored,
            "Zero" => Validity::None,
            _ => Validity::Unallocated,
        };
        // C# gives some stored flags a reason, too, and never shows it
        let reason = reason.filter(|_| expected != Validity::Stored);
        assert_eq!(
            (info.validity, &info.range, &info.usage, &info.reason),
            (expected, &range, &usage, &reason),
            "{flag}"
        );
        assert_eq!(info.tooltip(&words), tooltip, "{flag}");
    }
}

#[test]
fn the_places_of_flags_are_those_of_csharp() {
    for (number, fixture) in fixture().layouts.into_iter().enumerate() {
        let order = if fixture.is_byte { BitOrder::Byte } else { BitOrder::Dword };
        let source = fixture.source.iter().map(|(flag, at, length)| (*flag, *at, (*length).max(0) as usize));
        let layout = EventFlagLayout::new(order, fixture.per_chunk, fixture.bytes, source);
        let chunks: Vec<_> = layout.chunks().iter().map(|c| (c.first, c.offset, c.address, c.length)).collect();
        let regions: Vec<_> = layout.regions().iter().map(|r| (r.address, r.offset, r.length)).collect();
        assert_eq!((layout.size(), chunks, regions), (fixture.size, fixture.chunks, fixture.regions), "{number}");
        for expected in fixture.located {
            let found = layout.locate(expected[0]).map(|(index, mask)| {
                let address = layout.address_of(index).unwrap() as i64;
                vec![expected[0], index as i64, mask.into(), address]
            });
            assert_eq!(found.unwrap_or_else(|| vec![expected[0]]), expected, "{number}");
        }
        for (index, bit, expected) in fixture.places {
            let flag = layout.chunk_at(index).map_or(-2, |chunk| layout.flag_at(chunk, index, bit).unwrap_or(-1));
            assert_eq!(flag, expected, "{number}: {index}, {bit}");
        }
    }
}

#[test]
fn a_flag_is_found_where_it_is_stored() {
    for (order, per_chunk, bytes) in [(BitOrder::Byte, 1000, 125), (BitOrder::Dword, 1000, 128)] {
        // Two ranges share the first chunk
        let source = [(3000, 0x1000, bytes), (0, 0x1000, bytes), (7000, 0x9000, bytes)];
        let layout = EventFlagLayout::new(order, per_chunk, bytes, source);
        for flag in [1, 31, 32, 999, 3000, 3005, 7000, 7999] {
            let (index, mask) = layout.locate(flag).unwrap();
            let mut data = vec![0; layout.size()];
            data[index] = mask;
            assert!(layout.is_on(&data, flag));
            let expected = if flag < 7000 { vec![flag % 1000, 3000 + flag % 1000] } else { vec![flag] };
            assert_eq!(layout.on(&data, &(0..=i64::MAX)), expected);
            assert_eq!(layout.on(&data, &(flag..=flag)), [flag]);
        }
        assert_eq!(layout.locate(1000), None);
        assert_eq!(layout.stored(&(998..=3001)).collect::<Vec<_>>(), [998, 999, 3000, 3001]);
        assert_eq!(layout.stored(&(-5..=1)).collect::<Vec<_>>(), [1]);
        let (first, last) = (5000, 4000);
        assert_eq!(layout.stored(&(first..=last)).count(), 0);
    }
}

#[test]
fn a_list_with_a_number_that_is_too_great_is_refused() {
    assert!(EventFlagAllocation::new(&["99999999999,m10_00_00_00,0"], &tile_table()).is_err());
    assert!(EventFlagAllocation::new::<&str>(&[], b"{}").is_err());
}

// ---------------------------------------------------------------- The lists of a project

const FILES: [&str; 4] = ["legacymap", "openmap", "legacymap_dlc02", "openmap_dlc02"];

fn list_file(name: &str) -> String {
    format!("event/eventflag/{name}.eventflagalloclist.dcx")
}

/// Elden Ring with these lists.
fn with_lists(lists: &[&str]) -> Program {
    let files: Vec<_> = FILES.iter().take(lists.len()).map(|name| list_file(name)).collect();
    let program = Program::with_files(ER, &files.iter().map(String::as_str).collect::<Vec<_>>());
    for (file, list) in files.iter().zip(lists) {
        let list = dcx::compress(list.as_bytes(), DcxType::DcxDflt10000_44_9).unwrap();
        fs::write(program.folder.path().join("project").join(file), list).unwrap();
    }
    program
}

fn flags_of(program: &Program) -> EventFlags {
    program.host.read_project(program.id, |project| project.parts.get::<EventFlags>().cloned()).unwrap()
}

#[test]
fn a_flag_is_described_once_the_lists_are_read() {
    let program = with_lists(&["0,m10_00_00_00,0", "", "", ""]);
    let flags = flags_of(&program);
    let flag = |flag: i64| program.call("event-flags/flag", json!({ "flag": flag })).unwrap();
    let first = flag(10_000_500);
    assert_eq!(first["stored"], json!(null));
    assert_eq!(first["docs"], json!([flags.doc()]));
    until(|| !flags.is_reading());
    until(|| !program.take_changes(&json!(flags.doc())).is_empty());
    let known = flag(10_000_500);
    assert_eq!((&known["stored"], &known["on"]), (&json!(true), &json!(null)));
    let range = "Map m10_00_00_00 (legacy map)";
    assert!(known["summary"].as_str().unwrap().starts_with(range), "{known}");
    let unknown = flag(11_000_500);
    assert_eq!(unknown["stored"], false);
    assert!(unknown["summary"].as_str().unwrap().starts_with("Not stored by the game: Map m11_00_00_00"), "{unknown}");
    assert_eq!(flag(0)["summary"], json!(null));
}

#[test]
fn a_value_that_the_game_ignores_has_a_warning() {
    let program = with_lists(&["0,m10_00_00_00,0", "", "", ""]);
    let warnings = |value: i64| {
        let read = |project: &sb_contract::Project| {
            let all = decorations(project, &Link::Alias { aliases: AliasType::EventFlags }, &FieldValue::I64(value));
            Ok(all
                .into_iter()
                .filter(|decoration| matches!(decoration, Decoration::Warning { .. }))
                .collect::<Vec<_>>())
        };
        program.host.read_project(program.id, read).unwrap()
    };
    assert_eq!(warnings(11_000_500), []);
    flags_of(&program).read_allocation().unwrap();
    let [Decoration::Warning { text, tip }] = &warnings(11_000_500)[..] else { panic!("no warning") };
    assert!(text.starts_with("Not stored by the game: Map m11_00_00_00"), "{text}");
    assert!(tip.as_ref().unwrap().starts_with("The game does not store this flag"), "{tip:?}");
    for good in [0, -1, 10_000_500] {
        assert_eq!(warnings(good), [], "{good}");
    }
    // Another list of aliases with the same number
    let characters = |project: &sb_contract::Project| {
        Ok(decorations(project, &Link::Alias { aliases: AliasType::Characters }, &FieldValue::I64(11_000_500)))
    };
    let all = program.host.read_project(program.id, characters).unwrap();
    assert!(!all.iter().any(|decoration| matches!(decoration, Decoration::Warning { .. })));
}

#[test]
fn without_a_list_nothing_is_said() {
    // One is missing
    let program = with_lists(&["0,m10_00_00_00,0", "", ""]);
    let flags = flags_of(&program);
    assert!(flags.read_allocation().is_none());
    assert!(!flags.is_reading());
    assert_eq!(flags.warning(11_000_500), None);
    // Another game has none
    let program = Program::new(DS3);
    let flags = flags_of(&program);
    assert!(!flags.is_reading());
    assert!(flags.allocation().is_none());
}

// ---------------------------------------------------------------- A running game

/// A game with its flags, and where they are.
struct Game {
    process: Arc<FakeProcess>,
    /// The address of some chunks of flags, by their first flag.
    chunks: Vec<(i64, u64)>,
    order: BitOrder,
    /// The global with the manager.
    global: u64,
    /// A value that changes the tables when it is written.
    layout_value: u64,
}

const MANAGER: u64 = 0x200;
const FIELD_AREA: u64 = 0x208;

fn number(field: &sb_process::game_link::Field) -> usize {
    field.hex().unwrap() as usize
}

fn put(bytes: &mut [u8], at: usize, value: &[u8]) {
    bytes[at..at + value.len()].copy_from_slice(value);
}

fn start(program: &Program, game: ProjectType, id: u32) -> Game {
    let offsets = offsets(game);
    let mut code = FakeProgram::new(offsets.exe_name.as_str(), offsets.exe_version.as_str());
    let global = FakeProgram::global;
    code.skip_to(0x80);
    let relative = offsets.event_flag_man_relative_offset.as_str();
    // Twice, for the same global
    for _ in 0..2 {
        code.matching(offsets.event_flag_man_aob.as_str(), &[(relative, global(MANAGER))]);
        code.skip_to(0x100);
    }
    if !offsets.event_flag_field_area_aob.is_blank() {
        code.skip_to(0x200);
        let relative = offsets.event_flag_field_area_relative_offset.as_str();
        code.matching(offsets.event_flag_field_area_aob.as_str(), &[(relative, global(FIELD_AREA))]);
    }
    let process = program.computer.start(code.start(id));
    let layout = &offsets.event_flag_layout;
    let mut game = if layout.is("VirtualMemory") {
        tree(&process, &offsets)
    } else if layout.is("Sprj") {
        groups(&process, &offsets)
    } else {
        hashed(&process, &offsets)
    };
    game.global = global(MANAGER);
    game
}

/// Blocks 0, 6 and 1 in slots, and block 1043360 elsewhere. The blocks are in a tree with 1 at its root, or in no order for a
/// node that nobody knows.
fn tree(process: &Arc<FakeProcess>, offsets: &GameLinkOffsets) -> Game {
    let buffer = process.put_heap(vec![0; 125 * 10]);
    let far = process.put_heap(vec![0; 0x1000]);
    let nodes = process.put_heap(vec![0; 0x1000]);
    let node = |at: u64| nodes + at * 0x40;
    // The head is node 0. Its parent is the root
    let links = [(0, 1, 0), (2, 0, 3), (0, 1, 0), (0, 1, 4), (0, 3, 5), (0, 4, 0)];
    let values = [(0, 0_i32, 0), (1, 1, 2), (0, 1, 0), (6, 1, 7), (1_043_360, 2, far), (2_000_000, 9, 1)];
    for (at, ((left, parent, right), (key, kind, value))) in links.into_iter().zip(values).enumerate() {
        let mut bytes = [0; 0x38];
        put(&mut bytes, 0, &node(left).to_le_bytes());
        put(&mut bytes, 8, &node(parent).to_le_bytes());
        put(&mut bytes, 0x10, &node(right).to_le_bytes());
        bytes[0x19] = u8::from(at == 0);
        put(&mut bytes, 0x20, &(key as u32).to_le_bytes());
        put(&mut bytes, 0x28, &kind.to_le_bytes());
        put(&mut bytes, 0x30, &value.to_le_bytes());
        process.poke(node(at as u64), &bytes);
    }
    let mut manager = vec![0; 0x200];
    put(&mut manager, number(&offsets.event_flag_buffer_offset), &buffer.to_le_bytes());
    put(&mut manager, number(&offsets.event_flag_slot_count_offset), &10_i32.to_le_bytes());
    put(&mut manager, number(&offsets.event_flag_block_bytes_offset), &125_i32.to_le_bytes());
    put(&mut manager, number(&offsets.event_flag_block_flags_offset), &1000_i32.to_le_bytes());
    put(&mut manager, number(&offsets.event_flag_tree_offset), &node(0).to_le_bytes());
    put(&mut manager, number(&offsets.event_flag_tree_offset) + 8, &5_u64.to_le_bytes());
    let manager = process.put_heap(manager);
    process.poke(FakeProgram::global(MANAGER), &manager.to_le_bytes());
    let chunks = vec![(1000, buffer + 250), (0, buffer), (6000, buffer + 875), (1_043_360_000, far)];
    let layout_value = manager + number(&offsets.event_flag_layout_mode_offset) as u64;
    Game { process: process.clone(), chunks, order: BitOrder::Byte, global: 0, layout_value }
}

/// Group 1 with the category of all maps, that of m30_01, and one of a map that nobody knows.
fn groups(process: &Arc<FakeProcess>, offsets: &GameLinkOffsets) -> Game {
    let flags = process.put_heap(vec![0; 128 * 3]);
    let mut categories = vec![0; 0xA8 * 3];
    // Record 2 of all maps, record 5 of the others. One record is too small
    for (category, digit, data) in [(0, 2, flags), (1, 5, flags + 128), (2, 5, flags + 256)] {
        put(&mut categories, category * 0xA8 + digit * 0x10, &data.to_le_bytes());
        put(&mut categories, category * 0xA8 + digit * 0x10 + 8, &128_i64.to_le_bytes());
    }
    put(&mut categories, 0xA8, &flags.to_le_bytes());
    put(&mut categories, 0xA8 + 8, &64_i64.to_le_bytes());
    let categories = process.put_heap(categories);
    let mut table = vec![0; 0x18 * 10];
    put(&mut table, 0x18, &categories.to_le_bytes());
    put(&mut table, 0x18 + 8, &3_i32.to_le_bytes());
    let table = process.put_heap(table);
    let mut manager = vec![0; 0x400];
    put(&mut manager, number(&offsets.event_flag_groups_offset), &table.to_le_bytes());
    put(&mut manager, number(&offsets.event_flag_ready_offset), &[1]);
    let manager = process.put_heap(manager);
    process.poke(FakeProgram::global(MANAGER), &manager.to_le_bytes());

    // Two areas. The first has a block without a category, the second one with the first category
    let block_stride = number(&offsets.event_flag_world_block_stride);
    let area_stride = offsets.event_flag_world_area_stride.hex().unwrap_or(0x38) as usize;
    let block = |map: u32, category: i32| {
        let mut block = vec![0; block_stride];
        put(&mut block, 8, &map.to_le_bytes());
        put(&mut block, 0x20, &category.to_le_bytes());
        process.put_heap(block)
    };
    let mut areas = vec![0; area_stride * 2];
    for (at, block) in [block(0x0A00_0000, -1), block(0x1E01_0000, 0)].into_iter().enumerate() {
        put(&mut areas, at * area_stride + 0x20, &1_i32.to_le_bytes());
        put(&mut areas, at * area_stride + 0x28, &block.to_le_bytes());
    }
    let areas = process.put_heap(areas);
    let mut world = vec![0; 0x20];
    put(&mut world, 8, &2_i32.to_le_bytes());
    put(&mut world, 0x10, &areas.to_le_bytes());
    let world = process.put_heap(world);
    let mut field_area = vec![0; 0x100];
    put(&mut field_area, number(&offsets.event_flag_world_info_offset), &world.to_le_bytes());
    let field_area = process.put_heap(field_area);
    process.poke(FakeProgram::global(FIELD_AREA), &field_area.to_le_bytes());

    let chunks = vec![(10_002_000, flags), (13_015_000, flags + 128)];
    Game { process: process.clone(), chunks, order: BitOrder::Dword, global: 0, layout_value: table + 0x18 * 9 + 0xC }
}

/// Blocks 1 and 22 in one list, block 3 with only 10 bytes in the last.
fn hashed(process: &Arc<FakeProcess>, offsets: &GameLinkOffsets) -> Game {
    let flags = process.put_heap(vec![0; 1250 * 3]);
    let nodes = process.put_heap(vec![0; 0x100]);
    let nodes_of = [(1_u32, flags, 1250, nodes + 0x20), (22, flags + 1250, 1250, 0), (3, flags + 2500, 10, 0)];
    for (at, (key, data, size, next)) in nodes_of.into_iter().enumerate() {
        let mut node = [0; 0x18];
        put(&mut node, 0, &data.to_le_bytes());
        put(&mut node, 8, &i32::to_le_bytes(size));
        put(&mut node, 0xC, &key.to_le_bytes());
        put(&mut node, 0x10, &next.to_le_bytes());
        process.poke(nodes + at as u64 * 0x20, &node);
    }
    let buckets = number(&offsets.event_flag_buckets_offset);
    let count = number(&offsets.event_flag_bucket_count);
    let mut manager = vec![0; buckets + count * 8];
    put(&mut manager, buckets, &nodes.to_le_bytes());
    // Not an address: the list ends there
    put(&mut manager, buckets + 8, &7_u64.to_le_bytes());
    put(&mut manager, buckets + (count - 1) * 8, &(nodes + 0x40).to_le_bytes());
    let mut next = process.put_heap(manager);
    // What leads there: [[global] + 0x70] + 0x20
    let path: Vec<_> = offsets.event_flag_man_path.as_str().split('/').collect();
    for step in path.iter().rev() {
        let mut object = vec![0; 0x100];
        put(&mut object, usize::from_str_radix(&step[2..], 16).unwrap(), &next.to_le_bytes());
        next = process.put_heap(object);
    }
    process.poke(FakeProgram::global(MANAGER), &next.to_le_bytes());
    let chunks = vec![(10_000, flags), (220_000, flags + 1250), (30_000, flags + 2500)];
    Game { process: process.clone(), chunks, order: BitOrder::Byte, global: 0, layout_value: nodes + 0x40 + 0xC }
}

impl Game {
    fn place(&self, flag: i64) -> (u64, u8) {
        let chunk = |size: i64| self.chunks.iter().find(|(first, _)| *first == flag / size * size);
        let (first, address) = chunk(1000).or_else(|| chunk(10_000)).unwrap();
        let n = (flag - first) as u64;
        match self.order {
            BitOrder::Byte => (address + n / 8, 0x80 >> (n % 8)),
            BitOrder::Dword => {
                let bit = 31 - n % 32;
                (address + n / 32 * 4 + bit / 8, 1 << (bit % 8))
            }
        }
    }

    fn set(&self, flag: i64, on: bool) {
        let (address, mask) = self.place(flag);
        let [byte] = self.process.peek::<1>(address);
        self.process.poke(address, &[if on { byte | mask } else { byte & !mask }]);
    }

    fn is_on(&self, flag: i64) -> bool {
        let (address, mask) = self.place(flag);
        self.process.peek::<1>(address)[0] & mask != 0
    }
}

/// A project whose tool reads the game each time it asks.
fn watching(game: ProjectType) -> Program {
    let program = Program::new(game);
    let options = json!({ "paused": false, "interval": 0 });
    program.call("event-flags/options", options).unwrap();
    program
}

fn task(program: &Program, name: &str, args: Value) -> Value {
    let id = program.call(name, args).unwrap().as_u64().unwrap() as u32;
    let answer = program.host.shared.tasks().wait(sb_contract::TaskId(id)).unwrap();
    serde_json::from_str(&answer.into_json().unwrap()).unwrap()
}

fn poll(program: &Program) -> Value {
    task(program, "event-flags/poll", Value::Null)
}

/// The rows of a view, without the times.
fn rows(program: &Program, view: &str, filter: &str) -> Vec<Vec<String>> {
    let args = json!({ "view": view, "filter": filter });
    let list = program.call("list/open", json!({ "source": "event-flags/flags", "args": args })).unwrap();
    let found = program.call("event-flags/found", args).unwrap();
    assert_eq!(found["count"], list["count"]);
    let window = json!({ "list": list["list"], "first": 0, "count": 50 });
    let window = program.call("list/window", window).unwrap();
    program.call("list/close", json!({ "list": list["list"] })).unwrap();
    let cells = |row: &Value| serde_json::from_value::<Vec<String>>(row["cells"].clone()).unwrap();
    window["rows"].as_array().unwrap().iter().map(|row| cells(row).split_off(1)).collect()
}

/// The flags and states of a view.
fn shown(program: &Program, view: &str, filter: &str) -> Vec<String> {
    let line =
        |row: Vec<String>| row.iter().take(2).filter(|cell| !cell.is_empty()).cloned().collect::<Vec<_>>().join(" ");
    rows(program, view, filter).into_iter().map(line).collect()
}

/// Two flags of each kind of game that it stores, one that it doesn't, and how many it stores.
const GAMES: [(ProjectType, i64, i64, i64, u32); 7] = [
    (ER, 1_043_360_123, 6_500, 2_000, 4000),
    (NR, 1_043_360_123, 6_500, 2_000, 4000),
    (AC6, 1_043_360_123, 6_500, 2_000, 4000),
    (DS3, 13_015_031, 10_002_999, 13_010_000, 2000),
    (SDT, 13_015_031, 10_002_999, 13_010_000, 2000),
    (DS1R, 13_015_031, 10_002_999, 13_010_000, 2000),
    (DS2S, 225_000, 10_007, 30_080, 30_000),
];

/// Makes a game of the first three a loaded character.
fn load(game: &Game, kind: ProjectType) {
    if kind == ER {
        game.set(6001, true);
    } else if game.order == BitOrder::Byte && kind != DS2S {
        game.set(0, true);
    }
}

#[test]
fn flags_that_change_in_the_game_are_seen_in_every_game() {
    for (kind, one, other, missing, stored) in GAMES {
        let program = watching(kind);
        let game = start(&program, kind, 7);
        load(&game, kind);
        game.set(other, true);
        let state = poll(&program);
        assert_eq!(state["status"], "Watching", "{kind:?}: {state}");
        assert_eq!((&state["stored"], &state["supported"]), (&json!(stored), &json!(true)), "{kind:?}");
        assert_eq!(state["skipped"], u32::from(kind != DS2S), "{kind:?}");
        assert!(state["since"].is_i64());
        assert_eq!(shown(&program, "Changed", ""), Vec::<String>::new());
        assert_eq!(shown(&program, "Log", ""), ["Baseline"]);

        // Nothing changes, so nothing is new
        let version = poll(&program)["version"].clone();
        assert_eq!(poll(&program)["version"], version);
        game.set(one, true);
        assert_ne!(poll(&program)["version"], version);
        game.set(other, false);
        poll(&program);
        game.set(one, false);
        poll(&program);
        assert_eq!(shown(&program, "Changed", ""), [format!("{one} off"), format!("{other} off")]);
        let log = [format!("{one} off"), format!("{other} off"), format!("{one} on"), "Baseline".to_owned()];
        assert_eq!(shown(&program, "Log", ""), log, "{kind:?}");
        assert_eq!(rows(&program, "Changed", &one.to_string())[0][5], "2");

        let flag = |flag: i64| program.call("event-flags/flag", json!({ "flag": flag })).unwrap();
        assert_eq!((&flag(one)["stored"], &flag(one)["on"]), (&json!(true), &json!(false)), "{kind:?}");
        assert_eq!((&flag(missing)["stored"], &flag(missing)["on"]), (&json!(false), &json!(null)), "{kind:?}");
    }
}

#[test]
fn a_flag_is_changed_in_the_game() {
    for (kind, one, _, missing, _) in GAMES {
        let program = watching(kind);
        let game = start(&program, kind, 7);
        load(&game, kind);
        let write = |flag: i64, on: bool| {
            let state = task(&program, "event-flags/write", json!({ "flag": flag, "on": on }));
            (state["lastWrite"]["message"].as_str().unwrap().to_owned(), state["lastWrite"]["failed"] == true)
        };
        let not_watching = "Flags can only be changed while a character is loaded in normal play.";
        assert_eq!(write(one, true), (not_watching.to_owned(), true));
        poll(&program);
        game.process.take_calls();
        assert_eq!(write(one, true), (format!("Flag {one} set ON in the game."), false));
        assert!(game.is_on(one));
        let (address, mask) = game.place(one);
        assert_eq!(game.process.take_calls(), [ProcessCall::Write { address, bytes: vec![mask] }]);
        assert_eq!(write(one, true), (format!("Flag {one} is already ON."), false));
        assert_eq!(write(missing, true).0, format!("Flag {missing} isn't stored by the game, so it can't be changed."));
        assert_eq!(game.process.take_calls(), []);
        poll(&program);
        // The next one is the game's own
        assert_eq!(rows(&program, "Changed", "")[0][6], "written");
        game.set(one, false);
        poll(&program);
        assert_eq!(rows(&program, "Changed", "")[0][6], "");

        // The tables aren't the same any more, so the flag may be elsewhere
        game.process.poke(game.layout_value, &[9]);
        assert_eq!(write(one, true), (not_watching.to_owned(), true), "{kind:?}");
        assert_eq!(game.process.take_calls(), []);
        poll(&program);
        assert_eq!(shown(&program, "Log", "")[0], "Baseline");
    }
}

#[test]
fn a_flag_waits_for_another_tool() {
    let program = watching(DS3);
    let game = start(&program, DS3, 7);
    poll(&program);
    let operation = program.link().begin(sb_process::game_link::Activity::ReloadingWorld).unwrap();
    let state = task(&program, "event-flags/write", json!({ "flag": 13_015_031, "on": true }));
    assert_eq!(state["lastWrite"]["failed"], true);
    assert!(!game.is_on(13_015_031));
    drop(operation);
}

#[test]
fn a_loaded_save_is_a_new_start() {
    let program = watching(DS2S);
    let game = start(&program, DS2S, 7);
    poll(&program);
    game.set(10_001, true);
    poll(&program);
    // Every byte of a chunk
    game.process.poke(game.chunks[1].1, &[0xFF; 1250]);
    poll(&program);
    assert_eq!(shown(&program, "Log", ""), ["Load", "10001 on", "Baseline"]);
    assert_eq!(shown(&program, "Changed", ""), ["10001 on"]);
    assert_eq!(program.call("event-flags/found", json!({ "view": "On", "filter": "" })).unwrap()["count"], 10_001);
}

#[test]
fn elden_ring_has_no_character_until_its_constants_are_right() {
    let program = watching(ER);
    let game = start(&program, ER, 7);
    let no_character = "No character loaded: load a save to see its flags.";
    assert_eq!(poll(&program)["message"], no_character);
    game.set(6001, true);
    assert_eq!(poll(&program)["status"], "Watching");
    game.set(6000, true);
    let state = poll(&program);
    assert_eq!((&state["status"], &state["since"]), (&json!("NoCharacter"), &json!(null)));
    assert_eq!(program.call("event-flags/flag", json!({ "flag": 6001 })).unwrap()["on"], json!(null));
}

#[test]
fn what_is_wrong_is_said() {
    let program = watching(ER);
    assert_eq!(poll(&program)["status"], "NotRunning");
    let game = start(&program, ER, 7);
    let manager = game.process.peek::<8>(game.global);
    game.process.poke(game.global, &[0; 8]);
    let state = poll(&program);
    assert_eq!(state["status"], "NotFound");
    assert!(state["message"].as_str().unwrap().contains("still starting"), "{state}");
    game.process.poke(game.global, &manager);
    game.set(6001, true);
    assert_eq!(poll(&program)["status"], "Watching");

    // Another number of flags for each block
    let flags = u64::from_le_bytes(manager) + number(&offsets(ER).event_flag_block_flags_offset) as u64;
    game.process.poke(flags, &500_i32.to_le_bytes());
    let state = poll(&program);
    assert_eq!(state["status"], "Failed");
    assert!(state["message"].as_str().unwrap().contains("flags per block 500"), "{state}");
    game.process.poke(flags, &1000_i32.to_le_bytes());
    assert_eq!(poll(&program)["status"], "Watching");

    // The flags outside of the buffer can't be read
    game.process.block(game.chunks[3].1);
    let state = poll(&program);
    assert_eq!(state["status"], "Failed");
    assert!(state["message"].as_str().unwrap().contains(&format!("0x{:X}", game.chunks[3].1)), "{state}");
    game.process.unblock(game.chunks[3].1);
    assert_eq!(poll(&program)["status"], "Watching");

    // A table that leads nowhere
    let head = u64::from_le_bytes(manager) + number(&offsets(ER).event_flag_tree_offset) as u64;
    game.process.poke(head, &0x33_u64.to_le_bytes());
    assert_eq!(poll(&program)["status"], "Failed");

    game.process.end();
    let state = poll(&program);
    assert_eq!((&state["status"], &state["stored"]), (&json!("NotRunning"), &json!(0)));
    // A new one is another process, whose code is searched again
    let game = start(&program, ER, 8);
    game.set(6001, true);
    assert_eq!(poll(&program)["status"], "Watching");
}

#[test]
fn a_version_that_nobody_knows_is_searched_once() {
    let program = watching(DS3);
    let process = program.computer.start(FakeProgram::new("DarkSoulsIII.exe", "9.9.9.9").start(7));
    let state = poll(&program);
    assert_eq!(state["status"], "NotFound");
    assert!(state["message"].as_str().unwrap().contains("(9.9.9.9)"), "{state}");
    let scans = process.scans();
    poll(&program);
    assert_eq!(process.scans(), scans);
}

#[test]
fn a_game_without_offsets_and_a_system_without_games_are_never_asked() {
    let program = watching(BB);
    assert_eq!(poll(&program)["supported"], false);
    let program = Program::on(ER, &[], None);
    let state = program.call("event-flags/state", Value::Null).unwrap();
    assert!(state["unavailable"].is_string());
}

#[test]
fn it_is_read_no_more_often_than_asked_and_not_while_paused() {
    let program = watching(DS3);
    let game = start(&program, DS3, 7);
    poll(&program);
    program.call("event-flags/options", json!({ "paused": false, "interval": 60_000 })).unwrap();
    game.set(13_015_031, true);
    poll(&program);
    assert_eq!(shown(&program, "Changed", ""), Vec::<String>::new());
    program.call("event-flags/options", json!({ "paused": true, "interval": 0 })).unwrap();
    assert_eq!(poll(&program)["options"]["paused"], true);
    assert_eq!(shown(&program, "Changed", ""), Vec::<String>::new());
    program.call("event-flags/options", json!({ "paused": false, "interval": 0 })).unwrap();
    poll(&program);
    assert_eq!(shown(&program, "Changed", ""), ["13015031 on"]);
}

#[test]
fn a_new_start_a_cleared_history_and_the_end_of_the_connection() {
    let program = watching(DS3);
    let game = start(&program, DS3, 7);
    poll(&program);
    game.set(13_015_031, true);
    poll(&program);
    program.call("event-flags/reset-baseline", Value::Null).unwrap();
    game.set(13_015_031, false);
    poll(&program);
    assert_eq!(shown(&program, "Log", ""), ["Baseline", "13015031 on", "Baseline"]);
    program.call("event-flags/clear-history", Value::Null).unwrap();
    assert_eq!(shown(&program, "Log", ""), Vec::<String>::new());
    game.set(13_015_031, true);
    poll(&program);
    assert_eq!(rows(&program, "Changed", "")[0][5], "1");
    let state = task(&program, "event-flags/detach", Value::Null);
    assert_eq!((&state["status"], &state["options"]["paused"]), (&json!("Idle"), &json!(true)));
    assert_eq!(program.message(), "Not connected yet.");
    // The history stays
    assert_eq!(shown(&program, "Changed", ""), ["13015031"]);
}

#[test]
fn a_tool_that_waits_for_the_game_doesnt_wake_the_page() {
    let program = watching(ER);
    let doc = program.state()["docs"][0].clone();
    poll(&program);
    program.take_changes(&doc);
    for _ in 0..5 {
        poll(&program);
    }
    assert_eq!(program.take_changes(&doc), Vec::<u32>::new());
}

#[test]
fn filters_find_ids_ranges_names_and_what_a_range_is_for() {
    let program = with_lists(&["0,m10_00_00_00,0", "", "", ""]);
    flags_of(&program).read_allocation().unwrap();
    program.call("event-flags/options", json!({ "paused": false, "interval": 0 })).unwrap();
    // Before the game is read, by the lists
    let found = |view: &str, filter: &str| {
        program.call("event-flags/found", json!({ "view": view, "filter": filter })).unwrap()
    };
    assert_eq!((&found("Range", "")["needsRange"], &found("Range", "")["count"]), (&json!(true), &json!(0)));
    assert_eq!(found("Range", "10000500")["count"], 1000);
    assert_eq!(found("Range", "10006000-10005000")["count"], 1000);
    assert_eq!(found("Range", "0-1")["count"], 1);
    let all = found("Range", "1-4294967295");
    assert_eq!((&all["count"], &all["truncated"]), (&json!(200_000), &json!(true)));

    let game = start(&program, ER, 7);
    game.set(6001, true);
    game.set(1_043_360_123, true);
    game.set(1007, true);
    poll(&program);
    assert_eq!(found("Range", "0-9999")["count"], 2999);
    assert_eq!(shown(&program, "On", ""), ["1007 on", "6001 on", "1043360123 on"]);
    assert_eq!(shown(&program, "On", "1000-6001"), ["1007 on", "6001 on"]);
    assert_eq!(shown(&program, "On", " 60 "), ["6001 on", "1043360123 on"]);
    assert_eq!(shown(&program, "On", "M60_43_36"), ["1043360123 on"]);
    assert_eq!(shown(&program, "On", "SYSTEM flags"), ["1007 on"]);
    let named = rows(&program, "Named", "");
    assert!(!named.is_empty() && named.iter().all(|row| !row[2].is_empty()), "{named:?}");
    let first = named[0][2].to_uppercase();
    assert!(rows(&program, "Named", &first).iter().any(|row| row[0] == named[0][0]));
}
