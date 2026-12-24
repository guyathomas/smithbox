//! Event files as scripts, written and read back as in C# (parity-app/Generators/ScriptEmevdCode.cs), and the commands of the Code
//! window.

mod world;

use std::path::Path;

use ed_emevd::emevd_core::Layouts;
use ed_emevd::tools::code::{read, read_line, write, CodeNames, CodeProblem, Language, Written};
use sb_scripts::emevd::{EmevdCatalog, Event, Instruction, Parameter, RestBehaviorType};
use serde::Deserialize;
use serde_json::{json, Value as Json};
use world::World;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OfGame {
    names: String,
    files: Vec<OfFile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OfFile {
    comments: String,
    text: String,
    blocks: String,
    read: String,
    lines: String,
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

fn of_line(line: &Instruction) -> String {
    let args: String = line.arg_data.iter().map(|byte| format!("{byte:02X}")).collect();
    let args = if args.is_empty() { args } else { format!(":{args}") };
    let layer = line.layer.map(|layer| format!("/{layer}")).unwrap_or_default();
    format!("{}.{}{args}{layer}", line.bank, line.id)
}

fn of_param(param: &Parameter) -> String {
    let Parameter { instruction_index, target_start_byte, source_start_byte, byte_count, unk_id } = param;
    format!("{instruction_index},{target_start_byte},{source_start_byte},{byte_count},{unk_id}")
}

fn of_event(event: &Event) -> String {
    let rest = if event.rest_behavior as i32 == 0 { String::new() } else { format!(";{}", event.rest_behavior as i32) };
    let (lines, params) = (event.instructions.iter().map(of_line), event.parameters.iter().map(of_param));
    format!("{}{rest}|{}|{}", event.id, join(lines, " "), join(params, " "))
}

fn event_of(text: &str) -> Event {
    let [head, lines, params] = text.split('|').collect::<Vec<_>>()[..] else { panic!("{text}") };
    let mut head = head.split(';');
    let id = head.next().unwrap().parse().unwrap();
    let rest = match head.next() {
        Some("1") => RestBehaviorType::Restart,
        Some("2") => RestBehaviorType::End,
        _ => RestBehaviorType::Default,
    };
    let line = |line: &str| {
        let (line, layer) = line.split_once('/').map_or((line, None), |(line, layer)| (line, layer.parse().ok()));
        let (key, args) = line.split_once(':').unwrap_or((line, ""));
        let (bank, id) = key.split_once('.').unwrap();
        let byte = |at: usize| u8::from_str_radix(&args[at * 2..at * 2 + 2], 16).unwrap();
        let arg_data = (0..args.len() / 2).map(byte).collect();
        Instruction { bank: bank.parse().unwrap(), id: id.parse().unwrap(), arg_data, layer }
    };
    let param = |param: &str| {
        let n: Vec<i64> = param.split(',').map(|number| number.parse().unwrap()).collect();
        Parameter {
            instruction_index: n[0],
            target_start_byte: n[1],
            source_start_byte: n[2],
            byte_count: n[3] as i32,
            unk_id: n[4] as i32,
        }
    };
    Event {
        instructions: lines.split_whitespace().map(line).collect(),
        parameters: params.split_whitespace().map(param).collect(),
        ..Event::new(id, rest)
    }
}

fn problem(of: &CodeProblem) -> String {
    let key = of.key.strip_prefix("EMEVD_Code_").unwrap();
    format!("{}:{} {key} {}", of.line, of.column, of.args.join("|")).trim_end().to_owned()
}

/// As C# tells what was read.
fn told(language: Language, text: &str, events: &[Event], expected: &str) -> String {
    let code = match read(language, text, &events.iter().collect::<Vec<_>>()) {
        Ok(code) => code,
        Err(error) => return problem(&error),
    };
    let (changed, added) = code.counts();
    let head = format!("{changed},{added},{},{}", code.removed, i32::from(code.is_reordered));
    let events = code.events.iter().map(|read| match read.old {
        None => format!("+{}", of_event(&read.event)),
        Some(old) if read.is_changed => format!("{old}~{}", of_event(&read.event)),
        Some(old) => old.to_string(),
    });
    let said = code.events.iter().flat_map(|read| [&read.comment].into_iter().chain(&read.comments));
    let said = said.enumerate().filter_map(|(at, said)| {
        let said = said.as_ref().filter(|said| !said.is_empty())?;
        Some(format!("{at}={said}"))
    });
    let parts = [join(events, " "), join(said, " "), join(code.warnings.iter().map(problem), " ")];
    let mut like = expected.splitn(4, " / ").skip(1);
    let parts = parts.map(|part| short(part, like.next().unwrap_or_default()));
    format!("{head} / {}", parts.join(" / "))
}

#[test]
fn scripts_are_written_and_read_as_in_csharp() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read_json = |path: &Path| std::fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let (mut games, mut wrong) = (0, Vec::new());
    for path in std::fs::read_dir(here.join("tests/fixtures/emevd_code")).unwrap() {
        let path = path.unwrap().path();
        let name = path.file_name().unwrap();
        let theirs: OfGame = serde_json::from_slice(&read_json(&path)).unwrap();
        let layouts = here.join("../../../src/Smithbox.Data/Assets/EMEVD/Layouts").join(name);
        let catalog = EmevdCatalog::from_json(&String::from_utf8(read_json(&layouts)).unwrap()).unwrap();
        let made: Vec<Json> =
            serde_json::from_slice(&read_json(&here.join("tests/fixtures/emevd_core").join(name))).unwrap();
        let names = CodeNames::new(&catalog);
        let language = Language { layouts: Layouts::new(&catalog, false), names: &names };

        let defs = catalog.classes.values().flat_map(|class| class.instructions.values());
        let defs = defs.map(|def| format!("{}.{}={}", def.bank, def.id, names.name(def.bank, def.id)));
        let values =
            names.values().map(|(name, list)| format!("{list}.{}={name}", names.value(Some(list), name).unwrap()));
        let mut all: Vec<_> = defs.chain(values).collect();
        all.sort_unstable();
        assert_text(all.join(" "), &theirs.names, &format!("{name:?}"));

        assert_eq!(made.len(), theirs.files.len());
        for (index, (file, theirs)) in made.iter().zip(&theirs.files).enumerate() {
            let at = format!("{name:?} {index}");
            let events: Vec<_> = file["Events"]
                .as_array()
                .unwrap()
                .iter()
                .map(|event| event_of(event["In"].as_str().unwrap()))
                .collect();
            let shown: Vec<_> =
                events.iter().map(|event| (event.id % 3 == 0).then(|| format!("Name\n{}", event.id))).collect();
            let mut written: Vec<_> = events
                .iter()
                .zip(&shown)
                .map(|(event, name)| {
                    let comments = vec![None; event.instructions.len()];
                    Written { event, name: name.as_deref(), comment: None, comments }
                })
                .collect();
            for place in theirs.comments.split_whitespace() {
                let [event, line, text] = place.split(',').collect::<Vec<_>>()[..] else { panic!("{place}") };
                let (event, text) =
                    (&mut written[event.parse::<usize>().unwrap()], SAID[text.parse::<usize>().unwrap()]);
                match line.parse::<usize>() {
                    Ok(line) => event.comments[line] = Some(text),
                    Err(_) => event.comment = Some(text),
                }
            }
            let code = write(language, &written);
            assert_text(code.text.clone(), &theirs.text, &at);
            let block = |instruction: Option<usize>| instruction.map_or("-1".to_owned(), |line| line.to_string());
            let blocks = code.blocks.iter().map(|of| format!("{}:{}.{}", of.at, of.event, block(of.instruction)));
            assert_text(join(blocks, " "), &theirs.blocks, &at);
            assert_eq!(told(language, &code.text, &events, &theirs.read), theirs.read, "{at}");

            let lines: Vec<_> = code.text.split('\n').collect();
            let units = |line: &str, to: usize| line[..to].encode_utf16().count();
            let one = |line: &&str| {
                let Some((event, spans)) = read_line(language, line) else { return "-".to_owned() };
                let spans = spans
                    .iter()
                    .map(|span| format!("{}-{}:{}", units(line, span.start), units(line, span.end), span.offset));
                // C# keeps the last one of each place
                let mut params: Vec<&Parameter> = Vec::new();
                for param in &event.parameters {
                    match params.iter_mut().find(|known| known.target_start_byte == param.target_start_byte) {
                        Some(known) => *known = param,
                        None => params.push(param),
                    }
                }
                let params = join(params.into_iter().map(of_param), " ");
                format!("{}|{params}|{}", of_line(&event.instructions[0]), join(spans, " "))
            };
            assert_text(join(lines.iter().map(one), "\n"), &theirs.lines, &at);

            for edit in &theirs.edits {
                let mut lines = lines.clone();
                for change in &edit.edits {
                    let [at, removed, count, added] = change.splitn(4, '|').collect::<Vec<_>>()[..] else {
                        panic!("{change}")
                    };
                    let [at, removed, count] = [at, removed, count].map(|number| number.parse::<usize>().unwrap());
                    let added = added.split('\n').take(count);
                    lines.splice(at..at + removed, added);
                }
                let text = lines.join("\n");
                let found = told(language, &text, &events, &edit.read);
                if found != edit.read {
                    wrong.push(format!("{at} {:?}\n   found {found}\nexpected {}", edit.edits, edit.read));
                }
            }
        }
        games += 1;
    }
    let count = wrong.len();
    wrong.truncate(12);
    assert!(count == 0, "{count} differ:\n{}", wrong.join("\n"));
    assert_eq!(games, 11);
}

fn text_of(world: &World) -> Json {
    world.of_view("emevd/code/text")
}

fn apply(world: &World, shown: &Json, text: &str, follows: bool) -> sb_contract::Result<Json> {
    let args = json!({
        "view": 0, "file": shown["file"], "text": text, "version": shown["version"], "follows": follows,
    });
    world.try_call("emevd/code/apply", args)
}

#[test]
fn a_file_is_edited_as_a_script() {
    let world = World::at("10002000");
    let shown = text_of(&world);
    let text = shown["text"].as_str().unwrap();
    let block = |line: usize| {
        let blocks = shown["blocks"].as_array().unwrap();
        blocks.iter().find(|block| block[0] == line).unwrap()[1].clone()
    };
    assert_eq!(shown["name"], "m10_00_00_00");
    assert_eq!(shown["inexact"], Json::Null);
    assert_eq!(shown["warnings"].as_array().unwrap().len(), 1);
    assert!(text.contains("\n    Label1()\n"), "{text}");
    // What is selected is still selected after the edit, as the line itself is kept
    world.select(9, "One");
    let raw = world.line(9);

    // As it is: no step
    let same = apply(&world, &shown, text, false).unwrap();
    assert_eq!(same["state"], "Unchanged");
    assert_eq!(same["has_new_comments"], false);
    assert_eq!(same["version"], shown["version"]);

    let edited = text
        .replace("Goods, 100, Owned", "Goods, 101, Owned")
        .replace("    Label1()\n", "    # goes on here\n    Label1()\n    EndUnconditionally(End)\n");
    let edited = edited + "\n# new\nevent 10002200 restart:\n    Label2()  # said\n";
    let done = apply(&world, &shown, &edited, false).unwrap();
    assert_eq!((&done["state"], &done["has_new_comments"]), (&json!("Applied"), &json!(true)), "{done}");
    let after = text_of(&world);
    assert_eq!(after["version"], done["version"]);
    let after_text = after["text"].as_str().unwrap();
    assert!(after_text.contains("Goods, 101, Owned") && after_text.contains("event 10002200 restart:"), "{after_text}");
    // A comment after a line isn't one of the line's
    assert!(after_text.contains("# new") && !after_text.contains("said"), "{after_text}");
    assert_eq!(world.line(10), raw);
    assert_eq!(world.selected().0, [10]);
    world.run("emevd/code/write-comments", json!(null)).unwrap();

    // One undo takes all of it back, but not the comments of what is still there, as in the Script panel
    world.undo();
    let undone = text_of(&world);
    let undone_text = undone["text"].as_str().unwrap();
    assert_eq!(undone_text.replace("    # goes on here\n", ""), text);
    assert_eq!(block(1), undone["blocks"][1][1]);
}

#[test]
fn a_wrong_script_changes_nothing() {
    let world = World::at("10002000");
    let shown = text_of(&world);
    let text = shown["text"].as_str().unwrap();
    let refused = apply(&world, &shown, &text.replace("Label1()", "Lable1()"), false).unwrap();
    assert_eq!(refused["state"], "Refused");
    assert_eq!((&refused["problem"]["line"], &refused["problem"]["column"]), (&json!(13), &json!(4)), "{refused}");
    assert_eq!(text_of(&world)["text"], shown["text"]);
}

#[test]
fn a_script_of_an_older_file_is_refused() {
    let world = World::at("10002000");
    let shown = text_of(&world);
    let text = shown["text"].as_str().unwrap();
    let one = text.replace("Goods, 100", "Goods, 101");
    assert_eq!(apply(&world, &shown, &one, false).unwrap()["state"], "Applied");
    // Typed on while the first was applied
    let two = text.replace("Goods, 100", "Goods, 102");
    assert!(apply(&world, &shown, &two, false).is_err());
    assert_eq!(apply(&world, &shown, &two, true).unwrap()["state"], "Applied");
    // Something else changed the file in between
    world.undo();
    assert!(apply(&world, &shown, &one, true).is_err());
}

#[test]
fn the_caret_selects_and_calls_are_followed() {
    let world = World::at("10002000");
    let shown = text_of(&world);
    let file = &shown["file"];
    let lines = shown["blocks"].as_array().unwrap();
    let select = |block: &Json| world.call("emevd/code/select", json!({ "view": 0, "block": block }));
    let event = || world.of_view("emevd/view")["event"].clone();
    // A line of the first event
    select(&lines[2][1]);
    assert_eq!(event(), lines[0][1]);
    assert_eq!(world.of_view("emevd/view")["lines"], json!([lines[2][1]]));

    let follow = |id: i64| world.call("emevd/code/follow", json!({ "view": 0, "file": file, "id": id }));
    follow(10_002_000);
    assert_eq!(event(), shown["events"][1]["event"]);
    follow(5);
    assert_eq!(event(), shown["events"][1]["event"]);
    // In the file with the shared events
    follow(90);
    assert_eq!(world.of_view("emevd/view")["file"]["name"], "common_func");
    // The view shows another file by now
    select(&lines[2][1]);
    assert_eq!(world.of_view("emevd/view")["file"]["name"], "common_func");

    let words = world.call("emevd/code/words", json!(null));
    let of = |key: &str| words["instructions"].as_array().unwrap().iter().find(|of| of["key"] == key).unwrap().clone();
    assert_eq!((&of("i2000_0")["name"], &of("i2000_0")["call"]), (&json!("InitializeEvent"), &json!(1)));
    assert_eq!(of("i1014_1")["call"], Json::Null);
    assert!(words["values"].as_array().unwrap().iter().any(|value| value["name"] == "Goods"));
}

#[test]
fn words_are_explained() {
    let world = World::at("10002000");
    let file = text_of(&world)["file"].clone();
    let hover = |line: &str, word: &str, event: Json| {
        let start = line[..line.find(word).unwrap()].encode_utf16().count();
        let args = json!({
            "file": file, "line": line, "start": start, "end": start + word.encode_utf16().count(), "event": event,
        });
        world.call("emevd/code/hover", args)
    };
    let line = "    EndIfEventFlag(End, On, None, X0_4)  # é";
    let of = hover(line, "EndIfEventFlag", json!(10_002_000));
    assert!(of["signature"].as_str().unwrap().starts_with("EndIfEventFlag("), "{of}");
    assert_eq!(of["params"].as_array().unwrap().len(), 4);
    let of = hover(line, "X0_4", json!(10_002_000));
    let text = of.to_string();
    // What is passed for it
    assert!(text.contains("X0_4") && text.contains("71"), "{text}");
    assert_eq!(hover(line, "X0_4", json!(null)), Json::Null);
    let of = hover("    InitializeEvent(0, 10002000, 71)", "71", json!(0));
    assert!(of["signature"].as_str().unwrap().starts_with("71"), "{of}");
    assert!(!of["notes"].as_array().unwrap().is_empty(), "{of}");
    assert_eq!(hover("nothing here", "here", json!(null)), Json::Null);
}
