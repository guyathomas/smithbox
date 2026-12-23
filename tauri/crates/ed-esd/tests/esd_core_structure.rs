//! Rows, code, structural edits and comparisons are those of the C#, for the files of
//! `parity-app/Generators/EsdCoreStructure.cs`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

use ed_esd::esd_core::catalog::Catalog;
use ed_esd::esd_core::compare::{same_file, same_header, Comparison, Copier, Renumbering};
use ed_esd::esd_core::expr::{ALWAYS, NEVER};
use ed_esd::esd_core::layout::{self, machine_label, CommandsOf, ConditionsOf, Inside, Row, RowBlock};
use ed_esd::esd_core::structure::{Code, Flow, Visit};
use ed_esd::esd_core::structure_edit::{self as structure_edit, Refusal};
use ed_esd::esd_core::{Command, Condition, ConditionId, Editing, EsdModel, Machine, ScriptKind, State, StateId};
use indexmap::IndexSet;
use sb_containers::DcxType;
use sb_io::SoulsFile;
use sb_scripts::esd::{self as format, Esd};
use serde_json::{json, Value as Json};

fn fixture(name: &str) -> Vec<Json> {
    let path: PathBuf =
        [env!("CARGO_MANIFEST_DIR"), "tests/fixtures/esd_core/structure", &format!("{name}.json")].iter().collect();
    match serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap() {
        Json::Array(cases) => cases,
        one => vec![one],
    }
}

fn counter(from: u32) -> impl FnMut() -> u32 {
    let mut last = from - 1;
    move || {
        last += 1;
        last
    }
}

fn int(json: &Json) -> i64 {
    json.as_i64().unwrap()
}

fn list<T>(json: &Json, read: impl FnMut(&Json) -> T) -> Vec<T> {
    json.as_array().unwrap().iter().map(read).collect()
}

fn hex(data: &[u8]) -> String {
    data.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes().chunks(2).map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap()).collect()
}

/// A file as the fixtures write it. Its conditions have the ids of [`numbered`].
fn read(json: &Json) -> EsdModel {
    let commands = |json: &Json| {
        list(json, |text| {
            let mut parts = text.as_str().unwrap().split(' ');
            let (bank, id) = parts.next().unwrap().split_once(':').unwrap();
            format::CommandCall::new(bank.parse().unwrap(), id.parse().unwrap(), parts.map(unhex).collect())
        })
    };
    let conditions = |json: &Json| list(json, |number| format::ConditionId(int(number) as usize));
    let mut esd = Esd::new(true, 3);
    esd.conditions = list(&json["conditions"], |condition| format::Condition {
        target_state: condition[0].as_i64(),
        evaluator: unhex(condition[1].as_str().unwrap()),
        pass_commands: commands(&condition[2]),
        subconditions: conditions(&condition[3]),
    });
    for machine in json["machines"].as_array().unwrap() {
        let states = list(&machine[1], |state| {
            let to = format::State {
                entry_commands: commands(&state[1]),
                while_commands: commands(&state[2]),
                exit_commands: commands(&state[3]),
                conditions: conditions(&state[4]),
            };
            (int(&state[0]), to)
        });
        esd.state_groups.insert(int(&machine[0]), states.into_iter().collect());
    }
    EsdModel::from_esd(&esd, DcxType::None, &mut counter(1))
}

fn numbered(model: &EsdModel) -> Vec<ConditionId> {
    model.all_conditions().map(|(id, _)| id).collect()
}

/// As the fixtures write it.
fn dump(model: &EsdModel, machines: &[(i64, &Machine)]) -> Json {
    let states = machines.iter().flat_map(|(_, machine)| machine.values());
    let mut conditions: IndexSet<_> = states.flat_map(|state| &model[*state].conditions).copied().collect();
    let mut next = 0;
    while let Some(&id) = conditions.get_index(next) {
        conditions.extend(&model[id].subconditions);
        next += 1;
    }
    let numbers = |ids: &[ConditionId]| -> Vec<_> { ids.iter().map(|id| conditions.get_index_of(id)).collect() };
    let commands = |list: CommandsOf| -> Vec<_> {
        let text = |Command { bank, id, args }: &Command| {
            format!("{bank}:{id}{}", args.iter().map(|arg| format!(" {}", hex(arg))).collect::<String>())
        };
        list.get(model).iter().map(|id| text(&model[*id])).collect()
    };
    let state = |(id, state): (&i64, &StateId)| {
        let [entry, during, exit] = [CommandsOf::Entry, CommandsOf::During, CommandsOf::Exit].map(|of| of(*state));
        json!([id, commands(entry), commands(during), commands(exit), numbers(&model[*state].conditions)])
    };
    let machine = |(id, machine): &(i64, &Machine)| json!([id, machine.iter().map(state).collect::<Vec<_>>()]);
    let condition = |id: &ConditionId| {
        let Condition { target, evaluator, subconditions, .. } = &model[*id];
        json!([target, hex(evaluator), commands(CommandsOf::Pass(*id)), numbers(subconditions)])
    };
    json!({
        "machines": machines.iter().map(machine).collect::<Vec<_>>(),
        "conditions": conditions.iter().map(condition).collect::<Vec<_>>(),
    })
}

fn dump_all(model: &EsdModel) -> Json {
    dump(model, &model.machines().iter().map(|(id, machine)| (*id, &**machine)).collect::<Vec<_>>())
}

#[track_caller]
fn assert_same<T: PartialEq + std::fmt::Debug>(actual: &[T], expected: &[T]) {
    let first = actual.iter().zip(expected).position(|(actual, expected)| actual != expected);
    let at = first.unwrap_or(actual.len().min(expected.len()));
    assert!(actual == expected, "line {at}: {:?} instead of {:?}", actual.get(at), expected.get(at));
}

/// The rows as the fixtures write them, where conditions have numbers and commands say where they are.
fn describe(rows: &[Row], model: &EsdModel, machine: &Machine) -> Vec<String> {
    let numbers = numbered(model);
    let number = |id: ConditionId| format!("c{}", numbers.binary_search(&id).unwrap());
    let state_id = |state: StateId| format!("s{}", machine.iter().find(|(_, of)| **of == state).unwrap().0);
    let place = |list: CommandsOf| match list {
        CommandsOf::Entry(state) => (state_id(state), "Entry"),
        CommandsOf::During(state) => (state_id(state), "During"),
        CommandsOf::Exit(state) => (state_id(state), "Exit"),
        CommandsOf::Pass(condition) => (number(condition), "Pass"),
    };
    let describe = |row: &Row| {
        let text = match &row.block {
            RowBlock::Function { args } => format!("function {args}"),
            RowBlock::State { state, look } => {
                assert_eq!(row.state_id.map(|id| machine[&id]), Some(*state));
                let look = look.map(|look| {
                    let words = [
                        (look.inline, "inline"),
                        (look.loop_head, "loop"),
                        (look.waits, "waits"),
                        (look.stops, "stops"),
                    ];
                    format!(" ={}", words.iter().filter(|(is, _)| *is).map(|(_, word)| *word).collect::<String>())
                });
                format!("state{}", look.unwrap_or_default())
            }
            RowBlock::Section { list } => format!("section {}", place(*list).1),
            RowBlock::Command { command, list, index } => {
                assert_eq!(list.get(model)[*index], *command);
                let (of, list) = place(*list);
                format!("{of}.{list}[{index}]")
            }
            RowBlock::Condition { condition, list, index, shared, end_row, is_cut, look } => {
                assert!(list.get(model)[*index] == *condition && !is_cut);
                let of = match list {
                    ConditionsOf::State(state) => state_id(*state),
                    ConditionsOf::Condition(condition) => number(*condition),
                };
                let end = end_row.map_or("-1".to_owned(), |row| row.to_string());
                let look = look.map(|look| format!(" {:?} {:?}", look.flow, look.label)).unwrap_or_default();
                format!("{} {of}[{index}] x{shared} {end}{look}", number(*condition))
            }
            RowBlock::ConditionEnd { start_row } => {
                let RowBlock::Condition { condition, .. } = rows[*start_row].block else { panic!("{start_row}") };
                format!("end {} {start_row}", number(condition))
            }
        };
        format!("{} {} {text}", row.depth, row.state_id.unwrap_or(-1))
    };
    rows.iter().map(describe).collect()
}

#[test]
fn machines_are_shown_as_in_csharp() {
    let mut count = 0;
    for case in fixture("views") {
        let model = read(&case["esd"]);
        assert_eq!(dump_all(&model), case["esd"]);
        let numbers = numbered(&model);
        let calls: BTreeMap<_, _> = model.call_counts().into_iter().collect();
        assert_eq!(json!(calls.into_iter().collect::<Vec<_>>()), case["calls"]);
        for ((id, machine), expected) in model.machines().iter().zip(case["machines"].as_array().unwrap()) {
            let texts = |name: &str| list(&expected[name], |text| text.as_str().unwrap().to_owned());
            assert_eq!(json!(model.callers(*id)), expected["callers"]);
            let mut unreached: Vec<_> = model.unreached(machine).into_iter().collect();
            unreached.sort_unstable();
            assert_eq!(json!(unreached), expected["unreached"]);
            assert_same(&describe(&layout::rows(&model, machine), &model, machine), &texts("rows"));

            let code = Code::new(&model, machine);
            assert!(!code.is_cut());
            assert_same(&describe(&code.rows(&model, machine), &model, machine), &texts("code"));
            assert_eq!(json!(code.args), expected["args"]);
            let ids = |steps: &[usize]| steps.iter().map(|step| code.steps[*step].id).collect::<Vec<_>>();
            assert_eq!(json!(ids(&code.top)), expected["top"]);
            let steps: Vec<_> = code
                .steps
                .iter()
                .map(|step| {
                    let branch = |index: usize| {
                        let branch = &code.branches[index];
                        let place = &branch.place;
                        let target = model[place.condition].target;
                        assert_eq!(
                            branch.target.map(|step| code.steps[step].id),
                            target.filter(|id| machine.contains_key(id))
                        );
                        format!(
                            "{}c{} {:?} {:?} {}{}",
                            ".".repeat(place.depth),
                            numbers.binary_search(&place.condition).unwrap(),
                            branch.look.flow,
                            branch.look.label,
                            target.map(|id| id.to_string()).unwrap_or_default(),
                            if branch.fallthrough { " fall" } else { "" }
                        )
                    };
                    json!([step.id, ids(&step.after), step.branches.clone().map(branch).collect::<Vec<_>>()])
                })
                .collect();
            assert_same(&steps, expected["steps"].as_array().unwrap());
            let flows = [Flow::Inline, Flow::Next, Flow::Forward, Flow::Repeat, Flow::Goto, Flow::Missing];
            assert_eq!(json!(flows.map(|flow| code.count(flow))), expected["flows"]);
            count += 1;
        }
    }
    assert!(count > 70, "{count}");
}

/// The ID of what was made, or -1 as in C#.
fn edit(edit: &mut Editing, name: &str, args: &[Json], conditions: &[ConditionId]) -> Result<i64, Refusal> {
    let commands = |edit: &Editing, json: &Json| {
        let of_state = || edit.machine(int(&json[1])).unwrap()[&int(&json[2])];
        match json[0].as_str().unwrap() {
            "Entry" => CommandsOf::Entry(of_state()),
            "During" => CommandsOf::During(of_state()),
            "Exit" => CommandsOf::Exit(of_state()),
            _ => CommandsOf::Pass(conditions[int(&json[1]) as usize]),
        }
    };
    let arg = |index: usize| int(&args[index]);
    match name {
        "insert_after" => structure_edit::insert_after(edit, arg(0), arg(1)).map(|new| new.id),
        "add_branch" => structure_edit::add_branch(edit, arg(0), arg(1)).map(|new| new.id),
        "insert_call" => structure_edit::insert_call(edit, arg(0), arg(1), arg(2)).map(|new| new.id),
        "remove_step" => structure_edit::remove_step(edit, arg(0), arg(1)),
        "move_command" => {
            let (from, to) = (commands(edit, &args[0]), commands(edit, &args[2]));
            structure_edit::move_command(edit, from, arg(1) as usize, to, arg(3) as usize).map(|()| -1)
        }
        "new_machine" => structure_edit::new_machine(edit),
        "new_entry_machine" => Ok(structure_edit::new_entry_machine(edit)),
        "duplicate_machine" => structure_edit::duplicate_machine(edit, arg(0)),
        "delete_machine" => structure_edit::delete_machine(edit, arg(0)).map(|()| -1),
        _ => panic!("{name}"),
    }
}

/// Everything but the ids. Files where a transition leads nowhere can't be written.
fn content(model: &EsdModel) -> (Json, Option<Vec<u8>>) {
    (dump_all(model), model.to_esd().to_bytes().ok())
}

#[test]
fn edits_make_what_they_make_in_csharp() {
    let mut count = 0;
    for case in fixture("edits") {
        let mut model = read(&case["esd"]);
        let conditions = numbered(&model);
        let before = content(&model);
        let mut new_id = counter(1_000_000);
        for expected in case["edits"].as_array().unwrap() {
            let (name, args) = (expected[0].as_str().unwrap(), expected[1].as_array().unwrap());
            let context = format!("{name} {} of {}", expected[1], case["esd"]);
            let machines = model.machines().clone();
            let mut editing = Editing::new(&mut model, &mut new_id);
            let made = edit(&mut editing, name, args, &conditions);
            let mut step = editing.finish();
            count += 1;
            match made {
                Err(refusal) => {
                    assert_eq!(refusal.key(), expected[2], "{context}");
                    assert!(step.uids().is_empty(), "{context}");
                }
                Ok(id) => {
                    assert_eq!(id, expected[2], "{context}");
                    let after: Vec<_> = model
                        .machines()
                        .iter()
                        .map(|(id, machine)| {
                            let after = dump(&model, &[(*id, machine)]);
                            json!([id, after])
                        })
                        .collect();
                    let done = content(&model);
                    step.swap(&mut model);
                    assert_eq!(content(&model), before, "{context}");
                    let expected = list(&expected[3], |machine| match machine[1].as_str() {
                        Some(_) => {
                            json!([machine[0], dump(&model, &[(int(&machine[0]), &machines[&int(&machine[0])])])])
                        }
                        None => machine.clone(),
                    });
                    assert_eq!(after, expected, "{context}");
                    step.swap(&mut model);
                    assert_eq!(content(&model), done, "{context}");
                    step.swap(&mut model);
                }
            }
        }
    }
    assert!(count > 1000, "{count}");
}

#[test]
fn new_states_and_machines_are_numbered_as_in_csharp() {
    let ids = fixture("ids").remove(0);
    for label in ids["labels"].as_array().unwrap() {
        assert_eq!(machine_label(int(&label[0])), label[1]);
    }
    for next in ids["next"].as_array().unwrap() {
        let used = list(&next[0], int);
        let mut model = EsdModel::default();
        let mut new_id = counter(1);
        let mut edit = Editing::new(&mut model, &mut new_id);
        let states: Machine = used.iter().map(|id| (*id, edit.add_state(State::default()))).collect();
        assert_eq!(structure_edit::next_state_id(&states), next[1]);
        edit.machines_mut().extend(used.iter().map(|id| (*id, Default::default())));
        assert_eq!(structure_edit::next_sub_machine_id(&edit), next[2].as_i64());
        assert_eq!(structure_edit::next_entry_machine_id(&edit), next[3]);
    }
}

/// Where the C# would use an ID that is taken, or one below all others.
#[test]
fn a_new_id_is_always_free() {
    let mut model = EsdModel::default();
    let mut new_id = counter(1);
    let mut edit = Editing::new(&mut model, &mut new_id);
    let last_sub_machine = 0x7FFF_0000;
    edit.machines_mut().extend([last_sub_machine - 1, last_sub_machine].map(|id| (id, Default::default())));
    assert_eq!(structure_edit::next_entry_machine_id(&edit), last_sub_machine + 1);
    edit.machines_mut().insert(i64::MAX, Default::default());
    assert_eq!(structure_edit::next_entry_machine_id(&edit), 0);
    let state = edit.add_state(State::default());
    assert_eq!(structure_edit::next_state_id(&Machine::from([(0, state), (i64::MAX, state)])), 1);
    assert_eq!(structure_edit::next_state_id(&Machine::from([(i64::MAX - 1, state)])), i64::MAX);
}

#[test]
fn files_are_compared_and_copied_as_in_csharp() {
    let numbers =
        |json: &Json| -> HashMap<i64, i64> { list(json, |pair| (int(&pair[0]), int(&pair[1]))).into_iter().collect() };
    let with_header = |json: &Json| {
        let mut model = read(&json["esd"]);
        let header = &json["header"];
        model.header.name = header[2].as_str().map(str::to_owned);
        model.header.unk78 = int(&header[5]) as i32;
        model.header.end_alignment = int(&header[7]) as i32;
        model
    };
    for case in fixture("comparisons") {
        let (mut mine, theirs) = (with_header(&case["mine"]), with_header(&case["theirs"]));
        let new_ids = Renumbering {
            machines: numbers(&case["machines"]),
            states: list(&case["states"], |of| (int(&of[0]), numbers(&of[1]))).into_iter().collect(),
        };
        assert_eq!(same_header(&mine.header, &theirs.header), case["same_header"]);
        assert_eq!(same_file(&mine, &theirs), case["same_file"]);
        assert!(same_file(&mine, &mine.clone()));
        for same in case["same"].as_array().unwrap() {
            let id = int(&same["machine"]);
            let (a, b) = (mine.machine(new_ids.machine(id)).unwrap(), theirs.machine(id).unwrap());
            let compare = [Comparison::new(&mine, &theirs), Comparison::renumbered(&mine, &theirs, &new_ids, id)];
            assert_eq!(compare[0].machine_in_order(a, b), same["in_order"]);
            assert_eq!(compare[1].machine_in_order(a, b), same["renumbered_in_order"]);
            for (compare, (machine, states)) in
                compare.iter().zip([("as_is", "states"), ("renumbered", "renumbered_states")])
            {
                assert_eq!(compare.machine(a, b), same[machine]);
                let bits = |a: &StateId| {
                    b.values().map(|b| if compare.state(*a, *b) { '1' } else { '0' }).chain([' ']).collect::<String>()
                };
                assert_eq!(a.values().map(bits).collect::<String>(), same[states]);
            }
        }

        let catalog = Catalog::parse(case["catalogue"].as_str().unwrap()).unwrap();
        let catalog = catalog.of(ScriptKind::Talk).unwrap();
        let states = theirs.machines().values().flat_map(|machine| machine.values());
        let facts = |state: &StateId| {
            json!([theirs.targets(*state), theirs.callees(*state), theirs.talk_list_slots(*state, catalog)])
        };
        assert_eq!(json!(states.map(facts).collect::<Vec<_>>()), case["facts"]);

        let before = content(&mine);
        let mut new_id = counter(1_000_000);
        let mut edit = Editing::new(&mut mine, &mut new_id);
        let mut copier = Copier::new(&theirs, &new_ids);
        for (to, (id, machine)) in (500..).zip(theirs.machines()) {
            let mut copy = copier.machine(&mut edit, *id).unwrap();
            for (state_id, state) in machine.iter().take(2) {
                copy.insert(state_id + 300, copier.state(&mut edit, *state, *id));
            }
            edit.machines_mut().insert(to, copy.into());
        }
        let mut step = edit.finish();
        assert_eq!(dump_all(&mine), case["copied"]);
        step.swap(&mut mine);
        assert_eq!(content(&mine), before);
    }
}

#[test]
fn merged_conditions_are_shared_as_in_csharp() {
    for case in fixture("merged") {
        let mut model = read(&case["esd"]);
        let conditions = numbered(&model);
        let theirs = EsdModel::default();
        let new_ids = Renumbering::default();
        let mut copier = Copier::new(&theirs, &new_ids);
        let mut new_id = counter(1_000_000);
        let edit = Editing::new(&mut model, &mut new_id);
        for merged in case["merged"].as_array().unwrap() {
            let [mine, theirs, built, used] = [0, 1, 2, 3].map(|index| conditions[int(&merged[index]) as usize]);
            assert_eq!(copier.share_merged(&edit, mine, theirs, built), used, "{merged}");
        }
    }
}

/// A machine with the states 0, 1, 2, ..., and transitions to these states.
fn machine_of(targets: &[Vec<usize>], evaluator: &[u8]) -> EsdModel {
    let mut esd = Esd::new(true, 3);
    let states = targets.iter().enumerate().map(|(id, targets)| {
        let conditions =
            targets.iter().map(|target| esd.add_condition(format::Condition::new(*target as i64, evaluator.to_vec())));
        (id as i64, format::State { conditions: conditions.collect(), ..Default::default() })
    });
    let states = states.collect();
    esd.state_groups.insert(1, states);
    EsdModel::from_esd(&esd, DcxType::None, &mut counter(1))
}

fn reach(from: impl IntoIterator<Item = usize>, targets: &[Vec<usize>], without: Option<usize>) -> HashSet<usize> {
    let mut found = HashSet::new();
    let mut open: Vec<_> = from.into_iter().collect();
    while let Some(state) = open.pop() {
        if Some(state) != without && found.insert(state) {
            open.extend(&targets[state]);
        }
    }
    found
}

/// Larger machines than in the fixtures. A step must be drawn after the last one that all ways to it go through, which
/// is found here by leaving out each in turn.
#[test]
fn steps_are_drawn_where_all_ways_meet() {
    let mut seed = 7_u64;
    let mut random = |below: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % below
    };
    for case in 0..150 {
        let count = 2 + case % 45;
        let targets: Vec<Vec<_>> = (0..count)
            .map(|state| {
                // Mostly near each other, as in the game, so that the ways are long
                let near =
                    |random: &mut dyn FnMut(usize) -> usize| (state + random(5)).saturating_sub(1).min(count - 1);
                (0..random(4)).map(|_| if random(8) == 0 { random(count) } else { near(&mut random) }).collect()
            })
            .collect();
        let model = machine_of(&targets, &NEVER);
        let code = Code::new(&model, model.machine(1).unwrap());

        let mut roots = vec![0];
        let led: HashSet<_> = targets.iter().flatten().copied().collect();
        roots.extend((1..count).filter(|state| !led.contains(state)));
        while let Some(next) = (0..count).find(|state| !reach(roots.clone(), &targets, None).contains(state)) {
            roots.push(next);
        }
        let above: Vec<HashSet<_>> = (0..count)
            .map(|state| {
                let others = (0..count).filter(|other| *other != state);
                others.filter(|other| !reach(roots.clone(), &targets, Some(*other)).contains(&state)).collect()
            })
            .collect();
        let nearest = |state: usize| above[state].iter().copied().max_by_key(|other| above[*other].len());

        let mut drawn: Vec<_> = code
            .walk()
            .filter_map(|(visit, _)| match visit {
                Visit::Step(step) => Some(step),
                _ => None,
            })
            .collect();
        drawn.sort_unstable();
        assert_eq!(drawn, (0..count).collect::<Vec<_>>(), "{targets:?}");
        for state in 0..count {
            if !code.steps[state].look.inline {
                let list = nearest(state).map_or(&code.top, |above| &code.steps[above].after);
                assert!(list.contains(&state), "{state} of {targets:?}");
            }
        }
        for branch in &code.branches {
            let Some(target) = branch.target else { panic!("{targets:?}") };
            let is_loop = target == branch.step || above[branch.step].contains(&target);
            assert_eq!(branch.look.flow == Flow::Repeat, is_loop, "{targets:?}");
            assert_eq!(branch.inlined().is_some(), code.steps[target].look.inline, "{targets:?}");
        }
    }
}

/// Every condition is in the views, and nothing is repeated without end.
fn check_views(model: &EsdModel) -> (Vec<Row>, Code) {
    let machine = model.machine(1).unwrap();
    let rows = layout::rows(model, machine);
    let code = Code::new(model, machine);
    for rows in [&rows, &code.rows(model, machine)] {
        let shown = rows.iter().filter_map(|row| match row.block {
            RowBlock::Condition { condition, .. } => Some(condition),
            _ => None,
        });
        let hidden = code.branches.iter().filter(|branch| branch.fallthrough).map(|branch| branch.place.condition);
        let shown: HashSet<_> = shown.chain(hidden).collect();
        assert_eq!(shown.len(), model.conditions_of(machine).len());
        assert!(rows.len() < 1_500_000, "{}", rows.len());
    }
    (rows, code)
}

/// One state with these conditions, each of which has those with these numbers.
fn nested(count: usize, subconditions: impl Fn(usize) -> Vec<usize>, pass: usize) -> EsdModel {
    let mut esd = Esd::new(true, 3);
    esd.conditions = (0..count)
        .map(|index| format::Condition {
            subconditions: subconditions(index).into_iter().map(format::ConditionId).collect(),
            evaluator: ALWAYS.to_vec(),
            target_state: Some(0),
            pass_commands: vec![format::CommandCall::new(6, 1, Vec::new()); pass],
        })
        .collect();
    let state = format::State { conditions: vec![format::ConditionId(0)], ..Default::default() };
    esd.state_groups.insert(1, [(0, state)].into_iter().collect());
    EsdModel::from_esd(&esd, DcxType::None, &mut counter(1))
}

/// Files that no game has, but which must not end the program or keep it busy: these would have 2 to the power of 200
/// rows, a condition in 100,000 others, or itself in itself.
#[test]
fn damaged_files_are_no_trouble() {
    let last = 99_999;
    let deep = |index: usize| if index == last { vec![] } else { vec![index + 1] };
    let doubled = |index: usize| if index == 199 { vec![] } else { vec![index + 1; 2] };
    let circle = |length: usize| move |index: usize| vec![(index + 1) % length];
    for (model, is_cut) in [
        (nested(last + 1, deep, 0), false),
        (nested(200, doubled, 1), true),
        (nested(20_000, circle(20_000), 1), false),
        (nested(2, |_| vec![0; 5000], 5000), true),
        // Nothing is left out where what is repeated has nothing in it
        (nested(2, |index| vec![1; 150_000 * (1 - index)], 0), false),
    ] {
        let (rows, code) = check_views(&model);
        assert_eq!(code.is_cut(), is_cut);
        assert_eq!(rows.iter().any(|row| matches!(row.block, RowBlock::Condition { is_cut: true, .. })), is_cut);
        assert_eq!(code.branches.iter().any(|branch| branch.place.inside == Inside::Cut), is_cut);

        let mut copy = EsdModel::default();
        let mut new_id = counter(1);
        let mut edit = Editing::new(&mut copy, &mut new_id);
        let new_ids = Renumbering::default();
        let machine = Copier::new(&model, &new_ids).machine(&mut edit, 1).unwrap();
        edit.machines_mut().insert(1, machine.into());
        assert_eq!(structure_edit::duplicate_machine(&mut edit, 1), Ok(2));
        assert_eq!(structure_edit::insert_call(&mut edit, 1, 0, 2).map(|new| new.id), Ok(1));
        assert_eq!(structure_edit::check_delete_machine(&edit, 2), Err(Refusal::DeleteCalledMachine));
        edit.finish();
        let compare = Comparison::new(&copy, &model);
        assert!(compare.machine(copy.machine(2).unwrap(), model.machine(1).unwrap()));
        assert!(!compare.machine(copy.machine(1).unwrap(), model.machine(1).unwrap()));
    }
    // They only differ in length, so every condition of one is compared with every one of the other unless that is
    // noticed
    let circles = [40_000, 39_999].map(|length| nested(length, circle(length), 0));
    let first = |model: &EsdModel| model.machine(1).unwrap()[&0];
    assert!(Comparison::new(&circles[0], &circles[1]).state(first(&circles[0]), first(&circles[1])));
}

#[test]
fn large_machines_are_no_trouble() {
    let count = 50_000;
    let forward: Vec<Vec<_>> = (0..count).map(|state| vec![(state + 1).min(count - 1)]).collect();
    // Entered from both ends, so that no state is above any other
    let mut both_ways: Vec<Vec<_>> =
        (0..count).map(|state| vec![(state + 1).min(count - 1), state.max(1) - 1]).collect();
    both_ways[0].push(count - 1);
    let alone = vec![vec![]; count];
    // At the end of a long way, and at its start
    let mut far: Vec<Vec<_>> = (0..count / 2).map(|state| vec![state + 1]).collect();
    far[0].extend(count / 2 + 1..count);
    far.push((count / 2 + 1..count).collect());
    far.resize(count, vec![]);
    // A loop back to every state
    let mut loops = forward.clone();
    loops[count - 1] = (0..count).collect();
    for targets in [forward, both_ways, alone, far, loops] {
        let (_, code) = check_views(&machine_of(&targets, &ALWAYS));
        assert_eq!(code.walk().filter(|(visit, _)| matches!(visit, Visit::Step(_))).count(), count);
    }
}

/// The files that the tests of the format use.
#[test]
fn every_edit_is_undone_to_the_byte() {
    let folder: PathBuf = [env!("CARGO_MANIFEST_DIR"), "../sb-scripts/tests/fixtures/esd"].iter().collect();
    let mut count = 0;
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "bin") {
            continue;
        }
        let esd = Esd::from_bytes(&std::fs::read(&path).unwrap()).unwrap();
        let mut model = EsdModel::from_esd(&esd, DcxType::None, &mut counter(1));
        let before = model.to_esd().to_bytes().unwrap();
        let mut new_id = counter(1_000_000);
        let mut edits = vec![("new_machine", vec![]), ("new_entry_machine", vec![])];
        for (id, machine) in model.machines() {
            edits.extend(["duplicate_machine", "delete_machine"].map(|name| (name, vec![json!(id)])));
            for state in machine.keys() {
                let names = ["insert_after", "add_branch", "remove_step"];
                edits.extend(names.map(|name| (name, vec![json!(id), json!(state)])));
                edits.push(("insert_call", vec![json!(id), json!(state), json!(id)]));
            }
        }
        for (name, args) in edits {
            let mut editing = Editing::new(&mut model, &mut new_id);
            let made = edit(&mut editing, name, &args, &[]);
            let mut step = editing.finish();
            let after = model.to_esd().to_bytes().unwrap();
            assert_eq!(made.is_ok(), after != before);
            count += usize::from(made.is_ok());
            step.swap(&mut model);
            assert_eq!(model.to_esd().to_bytes().unwrap(), before, "{name} {args:?} of {}", path.display());
        }
    }
    assert!(count > 200, "{count}");
}

/// The page gets the rows in this form.
#[test]
fn rows_are_sent_with_their_ids() {
    let model = nested(1, |_| vec![], 1);
    let machine = model.machine(1).unwrap();
    let rows = Code::new(&model, machine).rows(&model, machine);
    let rows = rows.iter().map(|row| serde_json::to_string(row).unwrap() + "\n").collect::<String>();
    let expected = r#"{"depth":0,"stateId":null,"kind":"Function","args":0}
{"depth":1,"stateId":"0","kind":"State","state":3,"look":{"inline":false,"loopHead":true,"waits":false,"stops":false}}
{"depth":1,"stateId":"0","kind":"Condition","condition":2,"list":{"kind":"State","id":3},"index":0,"shared":1,"endRow":4,"isCut":false,"look":{"flow":"Repeat","label":"Then"}}
{"depth":2,"stateId":"0","kind":"Command","command":1,"list":{"kind":"Pass","id":2},"index":0}
{"depth":1,"stateId":"0","kind":"ConditionEnd","startRow":2}
"#;
    assert_eq!(rows, expected);
}
