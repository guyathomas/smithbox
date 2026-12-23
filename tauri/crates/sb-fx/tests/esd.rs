//! Compares what editing ESDs needs beyond their formats with the C# application (tauri/parity-app, EsdDlseEdd).

use indexmap::IndexMap;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4, DcxType};
use sb_fx::esd::binder::{self, WantedEsd};
use sb_fx::esd::{self, CommandList, CommandPlace, DlseSource};
use sb_fx::esddlse::{Event, EventId, ExternalEvent, Map, MapState, StateId, Target, Transition, TransitionId};
use sb_fx::EsdDlse;
use sb_io::{Error, SoulsFile};
use sb_scripts::esd::{CommandCall, Condition, ConditionId, Esd, State};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value;
use std::path::PathBuf;

fn path(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", name].iter().collect()
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn json<T: DeserializeOwned>(name: &str) -> T {
    serde_json::from_slice(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect()
}

fn dlse(name: &str) -> EsdDlse {
    EsdDlse::from_bytes(&fixture(name)).unwrap()
}

#[derive(Deserialize)]
struct EsdFixture {
    groups: Vec<GroupFixture>,
    conditions: Vec<ConditionFixture>,
}

#[derive(Deserialize)]
struct GroupFixture {
    id: i64,
    states: Vec<StateFixture>,
}

#[derive(Deserialize)]
struct StateFixture {
    id: i64,
    conditions: Vec<usize>,
    entry: Vec<CommandFixture>,
    exit: Vec<CommandFixture>,
    r#while: Vec<CommandFixture>,
}

#[derive(Deserialize)]
struct ConditionFixture {
    origin: Option<usize>,
    target: Option<i64>,
    pass: Vec<CommandFixture>,
    subconditions: Vec<usize>,
    evaluator: String,
}

#[derive(Deserialize)]
struct CommandFixture {
    origin: Option<usize>,
    bank: i32,
    id: i32,
    args: Vec<String>,
}

impl EsdFixture {
    fn load(self, original: EsdDlse) -> (Esd, DlseSource) {
        let mut esd = Esd::new(false, 1);
        let mut source = DlseSource { original, ..DlseSource::default() };
        let mut commands = |list: Vec<CommandFixture>, place: &dyn Fn(usize) -> Option<CommandPlace>| {
            let command = |(index, command): (usize, CommandFixture)| {
                if let Some(origin) = command.origin {
                    source.commands.insert(place(index).unwrap(), EventId(origin));
                }
                CommandCall::new(command.bank, command.id, command.args.iter().map(|arg| bytes(arg)).collect())
            };
            list.into_iter().enumerate().map(command).collect::<Vec<_>>()
        };
        for (i, condition) in self.conditions.into_iter().enumerate() {
            let id = ConditionId(i);
            esd.add_condition(Condition {
                target_state: condition.target,
                pass_commands: commands(condition.pass, &|index| Some(CommandPlace::Pass { condition: id, index })),
                subconditions: condition.subconditions.into_iter().map(ConditionId).collect(),
                evaluator: bytes(&condition.evaluator),
            });
            if let Some(origin) = condition.origin {
                source.conditions.insert(id, TransitionId(origin));
            }
        }
        for group in self.groups {
            let mut states = IndexMap::new();
            for from in group.states {
                let place =
                    |list| move |index| Some(CommandPlace::State { group: group.id, state: from.id, list, index });
                let state = State {
                    conditions: from.conditions.into_iter().map(ConditionId).collect(),
                    entry_commands: commands(from.entry, &place(CommandList::Entry)),
                    exit_commands: commands(from.exit, &place(CommandList::Exit)),
                    while_commands: commands(from.r#while, &|_| None),
                };
                states.insert(from.id, state);
            }
            esd.state_groups.insert(group.id, states);
        }
        (esd, source)
    }
}

#[test]
fn esd_dlse_is_converted() {
    #[derive(Deserialize)]
    struct Case {
        file: String,
        estimate: f64,
        refused: Option<String>,
        esd: Option<EsdFixture>,
        written: Option<String>,
        as_new: Option<String>,
    }
    let cases: Vec<Case> = json("esd/convert.json");
    assert_eq!(cases.len(), 23);
    for Case { file, estimate, refused, esd, written, as_new } in cases {
        let original = dlse(&file);
        assert_eq!(esd::estimate_header_a(&original), estimate, "{file}");
        let converted = esd::to_esd(&original);
        if let Some(refused) = refused {
            let error = converted.unwrap_err();
            assert!(matches!(error, Error::Unsupported(_)), "{file}: {error:?}");
            assert_eq!(error.to_string(), refused, "{file}");
            continue;
        }
        let converted = converted.unwrap();
        assert!(converted == esd.unwrap().load(original), "{file}");
        let (esd, source) = converted;
        assert_eq!(esd::from_esd(&esd, Some(&source)).unwrap().to_bytes().unwrap(), bytes(&written.unwrap()), "{file}");
        assert_eq!(esd::from_esd(&esd, None).unwrap().to_bytes().unwrap(), bytes(&as_new.unwrap()), "{file} as new");
    }
}

#[test]
fn esd_dlse_with_changes_is_written() {
    #[derive(Deserialize)]
    struct Case {
        file: String,
        esd: EsdFixture,
        problems: Vec<Problem>,
        can_hold_subconditions: Vec<bool>,
        written: Option<String>,
        refused: Option<String>,
    }
    #[derive(Deserialize)]
    struct Problem {
        kind: String,
        machine: i64,
        state: Option<i64>,
        detail: i64,
        text: String,
    }
    let cases: Vec<Case> = json("esd/edited.json");
    let (mut kinds, mut written_count) = (std::collections::BTreeSet::new(), 0);
    for (i, case) in cases.into_iter().enumerate() {
        let name = format!("{} {i}", case.file);
        let (esd, source) = case.esd.load(dlse(&case.file));

        let problems = esd::problems(&esd);
        assert_eq!(problems.len(), case.problems.len(), "{name}");
        for (problem, expected) in problems.iter().zip(&case.problems) {
            assert_eq!(problem.to_string(), expected.text, "{name}");
            let key = format!("ESD_Des_Problem_{}", expected.kind);
            assert_eq!(problem.kind.name_key(), key, "{name}");
            let place = (problem.machine, problem.state, problem.detail);
            assert_eq!(place, (expected.machine, expected.state, expected.detail), "{name}");
            kinds.insert(key);
        }
        let can_hold: Vec<_> =
            reached(&esd).iter().map(|&id| esd::can_hold_subconditions(&esd.conditions[id.0])).collect();
        assert_eq!(can_hold, case.can_hold_subconditions, "{name}");

        match (esd::from_esd(&esd, Some(&source)), case.written, case.refused) {
            (Ok(file), Some(written), None) => {
                assert_eq!(file.to_bytes().unwrap(), bytes(&written), "{name}");
                written_count += 1;
            }
            (Err(error), None, Some(refused)) => assert_eq!(error.to_string(), refused, "{name}"),
            (result, ..) => panic!("{name}: {result:?}"),
        }
    }
    assert_eq!(kinds.len(), 7, "{kinds:?}");
    assert!(written_count > 30, "{written_count}");
}

/// Every condition once, as the generator lists them.
fn reached(esd: &Esd) -> Vec<ConditionId> {
    fn add(esd: &Esd, id: ConditionId, found: &mut Vec<ConditionId>) {
        if !found.contains(&id) {
            found.push(id);
            esd.conditions[id.0].subconditions.iter().for_each(|&id| add(esd, id, found));
        }
    }
    let mut found = Vec::new();
    for state in esd.state_groups.values().flat_map(IndexMap::values) {
        state.conditions.iter().for_each(|&id| add(esd, id, &mut found));
    }
    found
}

/// A chain as deep as a damaged file can make it.
#[test]
fn esd_dlse_nested_deeply_is_converted() {
    const DEPTH: usize = 200_000;
    let transition = |i| match i {
        DEPTH => Transition { target: Some(Target::State(StateId(0))), ..Transition::default() },
        _ => Transition {
            target: Some(Target::Transition(TransitionId(i + 1))),
            pass_events: vec![EventId(0)],
            ..Transition::default()
        },
    };
    let file = EsdDlse {
        maps: vec![Map { id: 1, initial: Some(StateId(0)), states: vec![StateId(0)], transitions: Vec::new() }],
        states: vec![MapState { transitions: vec![TransitionId(0)], ..MapState::default() }],
        transitions: (0..=DEPTH).map(transition).collect(),
        events: vec![Event::Host(Default::default())],
        ..EsdDlse::default()
    };
    let (esd, source) = esd::to_esd(&file).unwrap();
    assert_eq!(esd.conditions.len(), DEPTH + 1);
    assert!(esd::problems(&esd).is_empty());
    let written = esd::from_esd(&esd, Some(&source)).unwrap();
    assert_eq!(written.transitions.len(), DEPTH + 1);
    assert_eq!(written.maps[0].transitions.len(), DEPTH + 1);
}

#[test]
fn esd_dlse_with_wrong_places_is_refused() {
    let file = |state: MapState, events| EsdDlse {
        maps: vec![Map { states: vec![StateId(0)], ..Map::default() }],
        states: vec![state],
        events,
        ..EsdDlse::default()
    };
    for state in [
        MapState { transitions: vec![TransitionId(3)], ..MapState::default() },
        MapState { entry_events: vec![EventId(3)], ..MapState::default() },
    ] {
        let error = esd::to_esd(&file(state, vec![Event::External(ExternalEvent::default())])).unwrap_err();
        assert_eq!(error.to_string(), "DES ESD: there is no object 3.");
    }
    let state = State { conditions: vec![ConditionId(4)], ..State::default() };
    let mut esd = Esd::new(false, 1);
    esd.state_groups.insert(1, [(0, state)].into_iter().collect());
    assert!(esd::problems(&esd).is_empty());
    assert_eq!(esd::from_esd(&esd, None).unwrap_err().to_string(), "DES ESD: there is no object 4.");
}

/// C# fails here too, with an error that doesn't say why: it only checks the target in the first of the machines.
#[test]
fn esd_dlse_condition_of_two_machines_needs_its_target_in_both() {
    let mut esd = Esd::new(false, 1);
    let shared = esd.add_condition(Condition { target_state: Some(5), ..Condition::default() });
    let state = State { conditions: vec![shared], ..State::default() };
    esd.state_groups.insert(1, [(0, state.clone()), (5, State::default())].into_iter().collect());
    esd.state_groups.insert(2, [(0, state)].into_iter().collect());
    let error = esd::from_esd(&esd, None).unwrap_err().to_string();
    assert!(error.contains("leads to state 5"), "{error}");
}

#[derive(Deserialize)]
struct Entry {
    flags: u8,
    id: i32,
    name: Option<String>,
    text: String,
}

impl From<Entry> for BinderFile {
    fn from(entry: Entry) -> Self {
        Self::new(FileFlags::from_bits_retain(entry.flags), entry.id, entry.name, entry.text.into_bytes())
    }
}

#[test]
fn esd_binders_get_the_wanted_esds() {
    #[derive(Deserialize)]
    struct Case {
        before: Vec<Entry>,
        canonical: bool,
        wanted: Vec<Wanted>,
        from: Option<String>,
        to: Option<String>,
        error: Option<String>,
        after: Option<Vec<Entry>>,
    }
    #[derive(Deserialize)]
    struct Wanted {
        name: String,
        text: Option<String>,
    }
    let cases: Vec<Case> = json("esd/binders.json");
    let mut errors = std::collections::BTreeSet::new();
    for (i, case) in cases.into_iter().enumerate() {
        let mut bnd = Bnd4 { files: case.before.into_iter().map(BinderFile::from).collect(), ..Bnd4::default() };
        let esds = bnd.files.iter().filter(|file| binder::is_esd(file));
        assert_eq!(binder::is_canonical(esds), case.canonical, "case {i}");
        let wanted = case.wanted.into_iter();
        let wanted = wanted.map(|esd| WantedEsd { entry_name: esd.name, bytes: esd.text.map(String::into_bytes) });
        let result = binder::apply(&mut bnd.files, wanted.collect(), case.from.as_deref().zip(case.to.as_deref()));
        match (result, case.after) {
            (Ok(()), Some(after)) => {
                let after: Vec<_> = after.into_iter().map(BinderFile::from).collect();
                assert_eq!(bnd.files, after, "case {i}");
            }
            (Err(error), None) => {
                assert_eq!(Some(error.to_string()), case.error, "case {i}");
                errors.insert(error.to_string().chars().take(20).collect::<String>());
            }
            (result, _) => panic!("case {i}: {result:?}, not {:?}", case.error),
        }
    }
    assert_eq!(errors.len(), 3, "{errors:?}");
}

#[test]
fn esd_binder_with_the_same_name_twice_is_refused() {
    let entry = |name: &str| BinderFile { name: Some(name.to_owned()), ..BinderFile::default() };
    let mut bnd = Bnd4 { files: vec![entry("N:\\a\\t1.esd"), entry("N:\\b\\T1.esd")], ..Bnd4::default() };
    let error = binder::apply(&mut bnd.files, Vec::new(), None).unwrap_err();
    assert_eq!(error.to_string(), "the binder has two entries named T1.esd");
}

/// The fixtures have a / there. They don't show the compression either, which a new ESD has from the others.
#[test]
fn esd_entry_names_end_the_folder_at_a_backslash() {
    let name = "N:\\talk\\m10_00_00_00\\t1.esd".to_owned();
    let old = BinderFile { name: Some(name), id: 7, compression_type: DcxType::DcxEdge, ..BinderFile::default() };
    let mut bnd = Bnd4 { files: vec![old], ..Bnd4::default() };
    assert_eq!(binder::entry_name(&bnd.files[0]), "t1.esd");
    let wanted = |name: &str| WantedEsd { entry_name: name.to_owned(), bytes: Some(vec![1]) };
    let retarget = Some(("m10_00_00_00", "m11_00_00_00"));
    binder::apply(&mut bnd.files, vec![wanted("t1.esd"), wanted("t0.esd")], retarget).unwrap();
    let names: Vec<_> = bnd.files.iter().map(|file| (file.id, file.name.as_deref().unwrap())).collect();
    assert_eq!(names, [(7, "N:\\talk\\m11_00_00_00\\t0.esd"), (8, "N:\\talk\\m11_00_00_00\\t1.esd")]);
    assert!(bnd.files.iter().all(|file| file.compression_type == DcxType::DcxEdge));
}

#[test]
fn esd_names() {
    let mut cases: Vec<Value> = json("esd/names.json");
    let taken: Vec<String> = serde_json::from_value(cases.remove(0)["taken"].take()).unwrap();
    let taken = || taken.iter().map(String::as_str);
    assert_eq!(cases.len(), 41);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let refusal = |key: &str, refusal: Option<&str>| assert_eq!(refusal, case[key].as_str(), "{key} {name:?}");
        refusal("talk", binder::name_refusal(name, taken(), true));
        refusal("other", binder::name_refusal(name, taken(), false));
        refusal("free", binder::name_refusal(name, [], false));
        refusal("talk_binder", binder::container_name_refusal(name, true, taken()));
        refusal("talk_file", binder::container_name_refusal(name, false, taken()));
        refusal("menu_binder", binder::container_name_refusal(name, false, taken()));
        assert_eq!(binder::suggest_name(name, taken()), case["suggested"], "{name:?}");
        assert_eq!(binder::suggest_name(name, []), case["suggested_free"], "{name:?}");
        let folder = case["folder"].as_str().unwrap();
        assert_eq!(binder::retarget_prefix(folder, name, "new"), case["retargeted"], "{name:?}");
    }
}

/// FNV-1a.
fn hash(data: &[u8]) -> String {
    let add = |hash: u64, &byte: &u8| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01B3);
    format!("{:016X}", data.iter().fold(0xCBF2_9CE4_8422_2325, add))
}

#[test]
fn esd_new_files() {
    #[derive(Deserialize)]
    struct Case {
        file: Option<String>,
        name: String,
        blank: String,
        copy: Option<String>,
        copy_of_other: Option<String>,
        renamed: Option<String>,
    }
    let folder = path("../../../sb-scripts/tests/fixtures/esd");
    let cases: Vec<Case> = json("esd/new_files.json");
    assert_eq!(cases.len(), 31);
    for case in cases {
        let sibling =
            case.file.as_ref().map(|file| Esd::from_bytes(&std::fs::read(folder.join(file)).unwrap()).unwrap());
        let blank = binder::blank(sibling.as_ref(), &case.name).to_bytes().unwrap();
        assert_eq!(blank, bytes(&case.blank), "{:?}", case.file);
        let Some(esd) = sibling else { continue };
        let name = esd.name.clone().unwrap_or_default().to_uppercase();
        let copy = |source| binder::copy(&esd, source, "t2").and_then(|copy| copy.to_bytes()).ok();
        assert_eq!(copy(&name).map(|data| hash(&data)), case.copy, "{:?}", case.file);
        assert_eq!(copy("other").map(|data| hash(&data)), case.copy_of_other, "{:?}", case.file);
        assert_eq!(binder::renamed_internal_name(&esd, &name, "t2"), case.renamed, "{:?}", case.file);
    }
}
