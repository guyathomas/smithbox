//! ESDs as scripts, written and read back as in C# (parity-app/Generators/ScriptEsdCode.cs), and the commands of the Code window.

mod made;
mod world;

use std::collections::HashMap;
use std::path::Path;

use ed_esd::esd_core::catalog::{Catalog, KindCatalog};
use ed_esd::esd_core::{Command, CommandId, EsdModel, ObjectId, ScriptKind};
use ed_esd::tools::code::{read, write, CodeNames, CodeProblem, Notes, ReadCommand, ReadCondition, ReadState};
use serde::Deserialize;
use serde_json::{json, Value as Json};
use world::{World, SUB};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OfFile {
    index: usize,
    game: String,
    comments: String,
    text: String,
    lines: String,
    read: String,
    edits: Vec<OfEdit>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OfEdit {
    /// `<line>|<lines removed>|<how many are added>|<lines added>`
    edits: Vec<String>,
    read: String,
}

const SAID: [&str; 5] = ["A comment", "Two\nlines", " with # and \"quotes\"", "one\n\n  three", "é"];

fn hash(text: &str) -> String {
    let hash =
        text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, b| (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("#{hash:016x}")
}

/// As C# shortens it, unless it was asked not to.
fn short(text: String, like: &str) -> String {
    let is_hash = like.starts_with('#') && like.len() == 17;
    if is_hash && text.encode_utf16().count() > 72 {
        hash(&text)
    } else {
        text
    }
}

#[track_caller]
fn assert_text(found: String, expected: &str, at: &str) {
    let whole = found.clone();
    assert!(short(found, expected) == expected, "{at}\n   found {whole}\nexpected {expected}");
}

fn join(items: impl IntoIterator<Item = String>, between: &str) -> String {
    items.into_iter().collect::<Vec<_>>().join(between)
}

fn hex(data: &[u8]) -> String {
    data.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn of_commands(commands: &[ReadCommand]) -> String {
    let text = |ReadCommand { command: Command { bank, id, args }, .. }: &ReadCommand| {
        format!("{bank}:{id}{}", join(args.iter().map(|arg| format!(",{}", hex(arg))), ""))
    };
    join(commands.iter().map(text), ";")
}

fn of_conditions(conditions: &[ReadCondition]) -> String {
    let text = |of: &ReadCondition| {
        let target = of.target.map(|id| id.to_string()).unwrap_or_default();
        let (pass, inner) = (of_commands(&of.pass), of_conditions(&of.subconditions));
        format!("({target} {} {pass}{inner})", hex(&of.evaluator))
    };
    join(conditions.iter().map(text), "")
}

fn of_state((id, state): (&i64, &ReadState)) -> String {
    let [entry, during, exit] = [&state.entry, &state.during, &state.exit].map(|list| of_commands(list));
    format!("{{{id} {entry}|{during}|{exit}|{}}}", of_conditions(&state.conditions))
}

/// The comments of a state and what is in it, as the walk of C# has them, with the commands of the file that they are for.
type Said<'r> = (Option<CommandId>, Option<&'r str>);

fn said(state: &ReadState) -> Vec<Said<'_>> {
    fn commands<'r>(of: &'r [ReadCommand], to: &mut Vec<Said<'r>>) {
        to.extend(of.iter().map(|of| (of.old, of.comment.as_deref())));
    }
    fn conditions<'r>(of: &'r [ReadCondition], to: &mut Vec<Said<'r>>) {
        for of in of {
            if !of.is_implied {
                to.push((None, of.comment.as_deref()));
            }
            commands(&of.pass, to);
            conditions(&of.subconditions, to);
        }
    }
    let mut to = vec![(None, state.comment.as_deref())];
    [&state.entry, &state.during, &state.exit].into_iter().for_each(|list| commands(list, &mut to));
    conditions(&state.conditions, &mut to);
    to
}

fn problem(of: &CodeProblem) -> String {
    format!("{}:{} {} {}", of.line, of.column, of.key, of.args.join("|")).trim_end().to_owned()
}

/// As C# tells what was read.
fn told(names: &CodeNames, text: &str, model: &EsdModel, expected: &str) -> String {
    let code = match read(names, text, model) {
        Ok(code) => code,
        Err(error) => return problem(&error),
    };
    let (changed, added) = code.counts();
    let head = format!("{changed},{added},{}", code.removed);
    let machines = code.machines.iter().map(|of| {
        let sign = match (of.is_new, of.is_changed) {
            (true, _) => "+",
            (_, true) => "~",
            _ => return of.id.to_string(),
        };
        format!("{}{sign}{}", of.id, join(of.states.iter().map(of_state), ""))
    });
    let said: Vec<_> = code.machines.iter().flat_map(|of| of.states.values()).flat_map(said).collect();
    // Of a command that is at several places C# knows only the last comment
    let last: HashMap<_, _> = said.iter().filter_map(|(old, said)| Some(((*old)?, (*said)?))).collect();
    let said = said.into_iter().enumerate().filter_map(|(at, (old, said))| {
        let said = old.and_then(|old| last.get(&old).copied()).or(said);
        Some(format!("{at}={}", said.filter(|said| !said.is_empty())?))
    });
    let parts = [join(machines, " "), join(said, " "), join(code.warnings.iter().map(problem), " ")];
    let mut like = expected.splitn(4, " / ").skip(1);
    let parts = parts.map(|part| short(part, like.next().unwrap_or_default()));
    format!("{head} / {}", parts.join(" / "))
}

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn catalog(game: &str) -> Catalog {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Smithbox.Data/Assets/ESD/Catalogues");
    Catalog::parse(&std::fs::read_to_string(folder.join(format!("{game}.json"))).unwrap()).unwrap()
}

/// The comments that the fixture gives a file, by the ids of the blocks.
fn comments_of(model: &EsdModel, places: &str) -> HashMap<u32, &'static str> {
    let conditions = made::numbered(model);
    let mut comments = HashMap::new();
    for place in places.split_whitespace() {
        let parts: Vec<_> = place.split(',').collect();
        let n: Vec<i64> = parts[1..].iter().map(|number| number.parse().unwrap()).collect();
        let at = |index: usize| n[index] as usize;
        let state = || model.machine(n[0]).unwrap()[&n[1]];
        let block = match parts[0] {
            "State" => state().uid(),
            "Entry" => model[state()].entry[at(2)].uid(),
            "During" => model[state()].during[at(2)].uid(),
            "Exit" => model[state()].exit[at(2)].uid(),
            "Condition" => conditions[at(0)].uid(),
            _ => model[conditions[at(0)]].pass[at(1)].uid(),
        };
        comments.insert(block, SAID[at(n.len() - 1)]);
    }
    comments
}

#[test]
fn names_are_those_of_csharp() {
    let games: Vec<Json> = serde_json::from_slice(&fixture("esd_code/names.json")).unwrap();
    assert_eq!(games.len(), 11);
    for theirs in games {
        let game = theirs["Game"].as_str().unwrap();
        let catalog = catalog(game);
        let kind = catalog.of(ScriptKind::Talk).unwrap();
        let names = CodeNames::new(Some(kind));
        let of_command = kind.commands.keys().map(|(bank, id)| format!("{bank}.{id}={}", names.name(*bank, *id)));
        let mut old: Vec<_> = kind.commands.values().flat_map(|def| &def.old_names).collect();
        old.sort_unstable();
        old.dedup();
        let of_old = old.into_iter().map(|name| {
            let of = names.find(name).ok().map(|(bank, id)| format!("{bank}.{id}"));
            format!("{name}={}", of.unwrap_or_default())
        });
        let mut all: Vec<_> = of_command.chain(of_old).collect();
        all.sort_unstable();
        assert_text(all.join(" "), theirs["Names"].as_str().unwrap(), game);
    }
}

#[test]
fn scripts_are_written_and_read_as_in_csharp() {
    let files: Vec<Json> = serde_json::from_slice(&fixture("esd_core/structure/views.json")).unwrap();
    let theirs: Vec<OfFile> = serde_json::from_slice(&fixture("esd_code/files.json")).unwrap();
    assert!(theirs.len() > 50);
    let mut catalogs: HashMap<&str, Catalog> = HashMap::new();
    let (mut wrong, mut edits) = (Vec::new(), 0);
    for theirs in &theirs {
        let model = made::read(&files[theirs.index]["esd"]);
        let of_game =
            (!theirs.game.is_empty()).then(|| &*catalogs.entry(&theirs.game).or_insert_with(|| catalog(&theirs.game)));
        let kind: Option<&KindCatalog> = of_game.and_then(|catalog| catalog.of(ScriptKind::Talk));
        let names = CodeNames::new(kind);
        let at = format!("file {}", theirs.index);
        let comments = comments_of(&model, &theirs.comments);
        let shown: HashMap<_, _> = model.machines().keys().map(|id| (*id, format!("Name\n{id}"))).collect();
        let comment = |block| comments.get(&block).copied();
        let name = |id| (id % 3 == 0).then(|| shown[&id].as_str());
        let code = write(&names, &model, Notes { comment: &comment, name: &name });
        assert_text(code.text.clone(), &theirs.text, &at);
        let machines = code.machines.iter().map(|of| format!("{}:{}", of.line, of.id));
        let states =
            code.machines.iter().flat_map(|of| of.states.iter().map(|(line, id)| format!("{line}:{}.{id}", of.id)));
        assert_text(join(machines.chain(states), " "), &theirs.lines, &at);
        assert_eq!(told(&names, &code.text, &model, &theirs.read), theirs.read, "{at}\n{}", code.text);

        for edit in &theirs.edits {
            let mut lines: Vec<_> = code.text.split('\n').collect();
            for change in &edit.edits {
                let [at, removed, count, added] = change.splitn(4, '|').collect::<Vec<_>>()[..] else {
                    panic!("{change}")
                };
                let [at, removed, count] = [at, removed, count].map(|number| number.parse::<usize>().unwrap());
                lines.splice(at..at + removed, added.split('\n').take(count));
            }
            let found = told(&names, &lines.join("\n"), &model, &edit.read);
            edits += 1;
            // C# fails at an odd number of digits
            if found != edit.read && edit.read != "raw" {
                wrong.push(format!("{at} {:?}\n   found {found}\nexpected {}", edit.edits, edit.read));
            }
        }
    }
    let count = wrong.len();
    wrong.truncate(12);
    assert!(count == 0, "{count} of {edits} differ:\n{}", wrong.join("\n"));
}

fn text_of(world: &World) -> Json {
    world.of_view("esd/code/text")
}

fn apply(world: &World, shown: &Json, text: &str, follows: bool) -> sb_contract::Result<Json> {
    let args = json!({
        "view": 0, "file": shown["file"], "text": text, "version": shown["version"], "follows": follows,
    });
    world.try_call("esd/code/apply", args)
}

/// The text, which has to have `old` once.
fn replaced(text: &Json, old: &str, new: &str) -> String {
    let text = text.as_str().unwrap();
    assert_eq!(text.matches(old).count(), 1, "{old}\n{text}");
    text.replace(old, new)
}

#[test]
fn a_file_is_edited_as_a_script() {
    let world = World::at_talk();
    let shown = text_of(&world);
    assert_eq!((&shown["name"], &shown["inexact"], &shown["warnings"]), (&json!("t300000"), &json!(null), &json!([])));
    let expected = "\
def m1():
    state 0:
        if GetEventFlag(70) == 1:
            state 1:
                x0()
            state 2:
                SetEventFlag(70, On)
                TalkToPlayer(100, -1, -1)
                goto 0
    state 5:
        c1_99(2)
        stop

def x0():
    state 0:
        if GetEventFlag(71) == 0 && GetEventFlag(3) == 1:
            SetEventFlag(70, Off)
            goto 0
";
    let machines = &shown["machines"];
    assert_eq!((&machines[1]["name"], &machines[1]["id"]), (&json!("x0"), &json!(SUB.to_string())));
    assert_eq!(shown["text"], expected);
    assert_eq!(machines[0]["states"], json!([[1, "0"], [3, "1"], [5, "2"], [9, "5"]]));

    // As it is: no step
    let same = apply(&world, &shown, expected, false).unwrap();
    assert_eq!((&same["state"], &same["has_new_comments"]), (&json!("Unchanged"), &json!(false)));
    assert_eq!(same["version"], shown["version"]);

    let (kept, changed) = (world.block("5", "Command"), world.blocks("2", "Command"));
    let edited = replaced(&shown["text"], "SetEventFlag(70, On)", "# opens it\n                SetEventFlag(72, On)");
    let edited = edited + "\ndef x1():\n    # the only one\n    state:\n        return 1\n";
    let done = apply(&world, &shown, &edited, false).unwrap();
    assert_eq!((&done["state"], &done["has_new_comments"]), (&json!("Applied"), &json!(true)), "{done}");
    let after = text_of(&world);
    assert_eq!(after["version"], done["version"]);
    let text =
        replaced(&json!(edited), "    state:\n        return 1\n", "    state 0:\n        return 1\n        stop\n");
    assert_eq!(after["text"], text);
    // What wasn't changed is still the same
    assert_eq!(world.block("5", "Command"), kept);
    let now = world.blocks("2", "Command");
    assert_eq!((now[0] == changed[0], now[1] == changed[1]), (false, true));
    world.run("esd/code/write-comments", json!({ "file": shown["file"] })).unwrap();

    world.undo();
    assert_eq!(text_of(&world)["text"], shown["text"]);
}

#[test]
fn comments_alone_are_no_step() {
    let world = World::at_talk();
    let shown = text_of(&world);
    let said = replaced(&shown["text"], "    state 5:", "    # nobody comes here\n    #\n    state 5:");
    let done = apply(&world, &shown, &said, false).unwrap();
    assert_eq!((&done["state"], &done["has_new_comments"]), (&json!("Unchanged"), &json!(true)));
    world.run("esd/code/write-comments", json!({ "file": shown["file"] })).unwrap();
    let file = world.folder.join("project/.smithbox/Project/ESD/Comments/m30_00_00_00.talkesdbnd.json");
    assert!(std::fs::read_to_string(&file).unwrap().contains("nobody comes here"));
    // The empty line at the end isn't kept
    let text = text_of(&world);
    assert_eq!(text["text"], said.replace("    #\n", ""));
    assert_eq!(text["inexact"], json!(null));
}

#[test]
fn a_wrong_script_changes_nothing() {
    let world = World::at_talk();
    let shown = text_of(&world);
    let refused = apply(&world, &shown, &replaced(&shown["text"], "x0()\n", "x3()\n"), false).unwrap();
    assert_eq!(refused["state"], "Refused");
    let problem = &refused["problem"];
    assert_eq!((&problem["line"], &problem["column"]), (&json!(4), &json!(16)));
    assert_eq!(problem["message"], "This file has no machine x3.");
    assert_eq!(text_of(&world)["text"], shown["text"]);
    // One that goes on forever
    let deep: String = (1..5000).map(|depth| format!("{}if 1:\n", " ".repeat(depth))).collect();
    let refused = apply(&world, &shown, &format!("def m1():\n{deep}"), false).unwrap();
    assert!(refused["problem"]["message"].as_str().unwrap().contains("too many"), "{refused}");
}

#[test]
fn a_script_of_an_older_file_is_refused() {
    let world = World::at_talk();
    let shown = text_of(&world);
    let one = replaced(&shown["text"], "c1_99(2)", "c1_99(3)");
    assert_eq!(apply(&world, &shown, &one, false).unwrap()["state"], "Applied");
    // Typed on while the first was applied
    let two = replaced(&shown["text"], "c1_99(2)", "c1_99(4)");
    assert!(apply(&world, &shown, &two, false).is_err());
    assert_eq!(apply(&world, &shown, &two, true).unwrap()["state"], "Applied");
    // Something else changed the file in between
    world.undo();
    assert!(apply(&world, &shown, &one, true).is_err());
}

#[test]
fn a_chain_that_is_too_long_can_only_be_read() {
    let world = World::at_talk();
    let shown = text_of(&world);
    // Each state is in the transition of the one before it, two levels further in
    let chain = |states: i64| -> String {
        let state = |id: i64| match id + 1 == states {
            true => format!("    state {id}:\n        stop\n"),
            false => format!("    state {id}:\n        if 0: goto {}\n", id + 1),
        };
        format!(
            "def m1():\n{}\n{}",
            (0..states).map(state).collect::<String>(),
            "def x0():\n    state 0:\n        stop\n"
        )
    };
    let made = apply(&world, &shown, &chain(100), false).unwrap();
    assert_eq!(made["state"], "Applied", "{made}");
    let shown = text_of(&world);
    assert_eq!(shown["inexact"], json!(null));
    assert_eq!(apply(&world, &shown, &chain(300), false).unwrap()["state"], "Applied");
    let long = text_of(&world);
    assert_eq!(long["inexact"], "1 machines would change, 0 comments would change.");
    // And nothing falls over, however long it is
    world.undo();
    assert_eq!(apply(&world, &text_of(&world), &chain(20_000), false).unwrap()["state"], "Applied");
    assert_eq!(text_of(&world)["inexact"], long["inexact"]);
}

#[test]
fn the_caret_selects_and_links_are_followed() {
    let world = World::at_talk();
    let file = text_of(&world)["file"].clone();
    let select = |machine: &str, state: Option<&str>| {
        world.call("esd/code/select", json!({ "view": 0, "file": file, "machine": machine, "state": state }));
        let panel = world.of_view("esd/view");
        (panel["machine"].clone(), panel["block"]["state"].clone())
    };
    assert_eq!(select("m1", Some("2")), (json!("1"), json!("2")));
    // A command that is selected in the state stays so
    let command = world.block("2", "Command");
    world.select(&command);
    select("m1", Some("2"));
    assert_eq!(world.of_view("esd/view")["block"], command);
    assert_eq!(select("x0", Some("77")), (json!(SUB.to_string()), json!(null)));
    // Nothing of the file, or of another one
    assert_eq!(select("x9", None), (json!(SUB.to_string()), json!(null)));
    world.call("esd/code/select", json!({ "view": 0, "file": 1, "machine": "m1", "state": null }));
    assert_eq!(world.of_view("esd/view")["machine"], SUB.to_string());

    let follow = |machine: &str, state: Option<&str>| {
        world.try_call("esd/code/follow", json!({ "view": 0, "machine": machine, "state": state }))
    };
    follow("m1", Some("5")).unwrap();
    let panel = world.of_view("esd/view");
    assert_eq!((&panel["machine"], &panel["block"]["state"]), (&json!("1"), &json!("5")));
    assert!(follow("m1", Some("6")).is_err() && follow("x7", None).is_err());
    follow("x0", None).unwrap();
    assert_eq!(world.of_view("esd/view")["machine"], SUB.to_string());
}

#[test]
fn words_are_listed_and_explained() {
    let world = World::at_talk();
    let words = world.of_view("esd/code/words");
    let of = |list: &str, name: &str| {
        words[list].as_array().unwrap().iter().find(|word| word["name"] == name).unwrap()["signature"].clone()
    };
    assert_eq!(of("commands", "SetEventFlag"), "SetEventFlag(eventFlagId, newFlagState)");
    assert!(of("functions", "GetEventFlag").as_str().unwrap().starts_with("GetEventFlag("));

    let file = text_of(&world)["file"].clone();
    let hover = |line: &str, word: &str| {
        let start = line[..line.find(word).unwrap()].encode_utf16().count();
        let end = start + word.encode_utf16().count();
        world.call("esd/code/hover", json!({ "file": file, "line": line, "start": start, "end": end }))
    };
    let command = hover("  SetEventFlag(70, 1)", "SetEventFlag");
    println!("{command:#}");
    assert_eq!(command["notes"][0], "Command 1:11");
    assert!(!command["description"].as_str().unwrap().is_empty());
    let function = hover("  if \"𝒳\" == GetEventFlag (70)", "GetEventFlag");
    println!("{function:#}");
    assert_eq!(function["notes"][0], "Function 15");
    assert!(function["signature"].as_str().unwrap().contains(") → "));
    assert_eq!(hover("  SetEventFlag", "SetEventFlag"), json!(null));
    assert_eq!(hover("  Nothing(1)", "Nothing"), json!(null));
}
