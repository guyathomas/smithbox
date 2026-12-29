//! `tests/fixtures/esd_core/bank` is made by `parity-app/Generators/EsdCoreBank.cs`: small projects, and what C# lists, says
//! and writes after each of a few steps.

mod esd_core_common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use ed_esd::esd_core::bank::*;
use ed_esd::esd_core::structure_edit::insert_call;
use ed_esd::esd_core::{Block, Command, Condition, Editing, EsdModel, ObjectId, StateId};
use ed_project::metadata_ui::ProjectEditor;
use esd_core_common::World;
use sb_containers::{dcx, read_file, BinderFile, Bnd4, DcxType, ReadOptions};
use sb_contract::bindings::assert_bindings;
use sb_contract::event::Event;
use sb_contract::*;
use sb_edit::testing::assert_undo;
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_scripts::Esd;
use sb_settings::{Localization, ParamSaveCompressionType, Settings};
use serde::Deserialize;
use serde_json::{json, Value};

const HISTORY: HistoryId = HistoryId { editor: "esd", view: 0 };
const TALK: &str = "script/talk/m30_00_00_00.talkesdbnd.dcx";
const COMMENTS: &str = "project/.smithbox/Project/ESD/Comments/m30_00_00_00.talkesdbnd.json";

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    game: String,
    files: BTreeMap<String, String>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    step: String,
    answer: Value,
    messages: Vec<String>,
    list: Option<Vec<String>>,
    unsaved: Vec<String>,
    written: BTreeMap<String, String>,
    gone: Vec<String>,
}

fn fixture<T: serde::de::DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/esd_core/bank/{name}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn from_base64(text: &str) -> Vec<u8> {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let value = |letter: u8| letters.iter().position(|l| *l == letter).unwrap() as u32;
    let mut data = Vec::new();
    for group in text.trim_end_matches('=').as_bytes().chunks(4) {
        let bits = group.iter().fold(0, |bits, letter| bits << 6 | value(*letter)) << (6 * (4 - group.len()));
        data.extend_from_slice(&bits.to_be_bytes()[1..group.len()]);
    }
    data
}

fn hash(data: impl IntoIterator<Item = u8>) -> String {
    let hash = data
        .into_iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

fn game_of(name: &str) -> ProjectType {
    (0..100).filter_map(ProjectType::from_number).find(|game| format!("{game:?}") == name).unwrap()
}

#[derive(Default)]
struct Events(Mutex<Vec<Event>>);

impl EventSink for Events {
    fn send(&self, event: &Event) {
        self.0.lock().unwrap().push(event.clone());
    }
}

impl World {
    /// With the list of its files.
    fn listed<'a>(game: ProjectType, files: impl IntoIterator<Item = (&'a str, Vec<u8>)>) -> Self {
        let world = Self::new(game, files);
        EsdEditor.load(&world.cx()).unwrap();
        world
    }

    fn of(case: &Case) -> Self {
        let files = case.files.iter().map(|(path, data)| (path.as_str(), from_base64(data)));
        Self::listed(game_of(&case.game), files)
    }

    /// One of the fixtures' projects, before its first step.
    fn named(name: &str) -> Self {
        Self::of(&fixture(name))
    }

    fn container(&self, name: &str) -> DocId {
        self.read(|_, bank| bank.find(name).unwrap().doc)
    }

    fn file(&self, container: &str, name: &str) -> u32 {
        self.read(|_, bank| {
            let mut files = bank.files_of(bank.find(container).unwrap());
            files.find(|file| file.name == name).unwrap().id
        })
    }

    /// Opens a container and gives the id of one of its files.
    fn open(&self, container: &str, file: &str) -> u32 {
        open(&self.cx(), self.container(container)).unwrap();
        self.file(container, file)
    }

    fn text(&self, key: &str) -> String {
        self.host.shared.get::<Localization>().get(key).to_string()
    }

    fn save(&self) -> SaveReport {
        EsdEditor.save(&self.cx(), SaveScope::All).unwrap()
    }

    fn change<R>(&self, file: u32, change: impl FnOnce(&mut Editing) -> R) -> Result<Option<R>> {
        self.edit(|project| {
            Ok(edit(project, 0, file, "ESD_Edit_Name", |esd| Ok(change(esd)))?.map(|(answer, _)| answer))
        })
    }

    fn unsaved(&self) -> Vec<String> {
        self.read(|project, _| EsdEditor.unsaved(project).into_iter().map(|file| file.name).collect())
    }

    /// With `TIME` in place of the time.
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        fn add(folder: &Path, root: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    add(&path, root, files);
                } else {
                    let name = path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
                    let name = match name.split_once("/.backup/") {
                        Some((before, after)) => {
                            format!("{before}/.backup/TIME_deleted/{}", after.split_once("_deleted/").unwrap().1)
                        }
                        None => name,
                    };
                    files.insert(name, fs::read(&path).unwrap());
                }
            }
        }
        let mut files = BTreeMap::new();
        for part in ["game", "project"] {
            add(&self.folder.join(part), &self.folder, &mut files);
        }
        files
    }

    fn list(&self, skipped: &[DocId]) -> Vec<String> {
        let infos = self.call("esd/containers", Value::Null);
        self.read(|_, bank| {
            let line = |(container, info): (&Container, &Value)| {
                let is = |flag: bool, text: &'static str| if flag { text } else { "" };
                let files: Vec<_> = bank.files_of(container).map(|file| &*file.name).collect();
                assert_eq!(
                    (&info["container"], &info["isBinder"]),
                    (&json!(container.doc), &json!(container.is_binder))
                );
                format!(
                    "{} {} {} {}{}{}{}{}{}{}: {}",
                    info["kind"].as_str().unwrap(),
                    info["name"].as_str().unwrap(),
                    info["path"].as_str().unwrap(),
                    is(info["isNew"] == true, "new "),
                    is(info["inProject"] == true, "project "),
                    is(container.in_game, "game "),
                    is(info["isReverting"] == true, "reverting "),
                    is(info["isUnsaved"] == true, "unsaved "),
                    is(info["state"]["kind"] == "Read", "read "),
                    is(info["state"]["kind"] == "Failed", "failed "),
                    files.join(" ")
                )
            };
            let all = bank.containers().zip(infos["containers"].as_array().unwrap());
            all.filter(|(container, _)| !skipped.contains(&container.doc)).map(line).collect()
        })
    }

    /// The answer and what the user is told.
    fn run(&self, step: &str) -> (Value, Vec<String>) {
        let words: Vec<_> = step.split(' ').collect();
        let cx = self.cx();
        let container = || self.container(words[1]);
        let file = || self.file(words[1], words[2]);
        let number = |index: usize| words[index].parse::<i64>().unwrap();
        let entry_of = |esd: &EsdModel| state(esd, number(3), number(4));
        let file_edit = |edit: &dyn Fn(&mut Project, u32) -> Result<()>| {
            let file = file();
            self.edit(|project| edit(project, file))
        };
        let done = match words[0] {
            "open" => {
                let error = open(&cx, container()).err().map(|error| error.message);
                let answer = self.describe(container(), error.as_deref());
                let files = answer["Files"].as_array().unwrap().iter();
                let failed = files.filter_map(|file| Some(file["Error"].as_str()?.to_owned())).collect::<Vec<_>>();
                return (answer, error.into_iter().chain(failed).collect());
            }
            "suggest" => {
                let stem = self.read(|project, bank| {
                    let files = &project.parts.get::<ProjectModel>().unwrap().files;
                    bank.suggest_stem(bank.find(words[1]).unwrap().doc, |path| files.fs().exists(path)).unwrap()
                });
                return (stem.into(), Vec::new());
            }
            "save" => {
                let report = self.save();
                let failed = report.failed.into_iter().map(|failed| failed.error.message);
                return (Value::Null, failed.chain(report.warnings).collect());
            }
            "header" => self
                .change(file(), |esd| match esd.dlse.is_some() {
                    true => esd.header_mut().name = Some(words[3].to_owned()),
                    false => esd.header_mut().unk70 = number(3) as i32,
                })
                .map(drop),
            "removeEntry" => self
                .change(file(), |esd| {
                    let state = entry_of(esd);
                    esd.state_mut(state).entry.remove(number(5) as usize);
                })
                .map(drop),
            "bank" | "argument" => self
                .change(file(), |esd| {
                    let command = esd[entry_of(esd)].entry[number(5) as usize];
                    let command = esd.command_mut(command);
                    match words[0] {
                        "bank" => command.bank = number(6) as i32,
                        _ => command.args[0] = u32::from_str_radix(words[6], 16).unwrap().to_be_bytes()[2..].to_vec(),
                    }
                })
                .map(drop),
            "comment" => {
                let block = self.block(file(), words[3], words[4]);
                set_comment(&cx, block, &words[5..].join(" "))
            }
            "duplicateFile" => file_edit(&|project, file| duplicate_file(project, 0, file, words[3]).map(drop)),
            "renameFile" => file_edit(&|project, file| rename_file(project, 0, file, words[3]).map(drop)),
            "deleteFile" => file_edit(&|project, file| delete_file(project, 0, file).map(drop)),
            "blankFile" => {
                let container = container();
                self.edit(|project| add_blank_file(project, 0, container, words[2]).map(drop))
            }
            "duplicate" => duplicate_container(&cx, 0, container(), words[2]).map(drop),
            "new" => new_binder(&cx, 0, container(), words[2], words[3]).map(drop),
            "delete" => delete_container(&cx, 0, container()).map(drop),
            "undo" => self.edit(|project| project.undo(HISTORY).map(drop)),
            "redo" => self.edit(|project| project.redo(HISTORY).map(drop)),
            _ => panic!("{step}"),
        };
        (Value::Null, done.err().map(|error| error.message).into_iter().collect())
    }
}

fn state(esd: &EsdModel, machine: i64, state: i64) -> StateId {
    esd.machine(machine).unwrap()[&state]
}

/// The block at one of the anchors that comments have.
fn block(esd: &EsdModel, machine: &str, anchor: &str) -> Option<Block> {
    let mut parts = anchor.split('/');
    let machine = esd.machine(machine.parse().ok()?)?;
    let state = *machine.get(&parts.next()?.parse::<i64>().ok()?)?;
    let mut block = Block::State(state);
    let mut conditions = &esd[state].conditions;
    let mut list = &esd[state].entry;
    for part in parts {
        match part {
            "entry" => continue,
            "exit" => list = &esd[state].exit,
            "while" => list = &esd[state].during,
            _ => {
                let index: usize = part.trim_start_matches(['c', 'p']).parse().ok()?;
                if !part.starts_with('c') {
                    return list.get(index).copied().map(Block::Command);
                }
                let condition = *conditions.get(index)?;
                (conditions, list) = (&esd[condition].subconditions, &esd[condition].pass);
                block = Block::Condition(condition);
            }
        }
    }
    Some(block)
}

impl World {
    fn call(&self, name: &str, args: Value) -> Value {
        let call = Call { name: name.to_owned(), project: Some(self.id), args };
        let answer = self.host.call(call).unwrap_or_else(|error| panic!("{name}: {error}"));
        serde_json::from_str(&answer.into_json().unwrap()).unwrap()
    }

    fn call_task(&self, name: &str, args: Value) {
        let task = serde_json::from_value(self.call(name, args)).unwrap();
        self.host.shared.tasks().wait(task).unwrap();
    }

    /// The id of the block at an anchor, as comments have them.
    fn block(&self, file: u32, machine: &str, anchor: &str) -> u32 {
        self.read(|_, bank| block(bank.model(file).unwrap(), machine, anchor).unwrap().uid())
    }

    fn comment(&self, block: u32) -> Option<String> {
        self.read(|_, bank| Some(bank.find_block(block)?.0.comment(block)?.to_owned()))
    }

    /// A container as C# tells about it, by the commands where there are some.
    fn describe(&self, doc: DocId, error: Option<&str>) -> Value {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let of_container = self.call("esd/containers", Value::Null)["containers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|container| container["container"] == doc.0)
            .unwrap()
            .clone();
        let expected = if error.is_some() { "Failed" } else { "Read" };
        assert_eq!(of_container["state"]["kind"], expected);
        let files = self.call("esd/files", json!({ "container": doc }));
        let files = files["files"].as_array().unwrap().iter().map(|info| {
            let id = info["file"].as_u64().unwrap() as u32;
            let (entry_name, model, is_dlse, names) = self.read(|_, bank| {
                let file = bank.file(id).unwrap();
                let states = [1000, 1001].iter().flat_map(|machine| (-9..100).map(move |state| (*machine, state)));
                let name = |(machine, state)| Some(format!("{machine} {state} {}", file.state_name(machine, state)?));
                (
                    file.entry_name.clone(),
                    file.model().cloned(),
                    file.is_dlse,
                    states.filter_map(name).collect::<Vec<_>>(),
                )
            });
            let Some(model) = model else {
                return json!({ "Name": info["name"], "EntryName": entry_name, "Error": info["error"]["message"] });
            };
            let machines = self.call("esd/machines", json!({ "file": id }));
            let machines = machines["machines"].as_array().unwrap().iter().map(|machine| {
                let name = text(&machine["name"]);
                format!("{} {} {} {name}", text(&machine["id"]), text(&machine["label"]), machine["stateCount"])
            });
            let data = match is_dlse {
                true => model.to_dlse().unwrap().to_bytes().unwrap(),
                false => model.to_esd().to_bytes().unwrap(),
            };
            let compression = model.dlse.as_ref().map_or(model.compression, |origin| origin.compression);
            json!({
                "Name": info["name"],
                "EntryName": entry_name,
                "Compression": format!("{compression:?}"),
                "Alias": text(&info["alias"]),
                "IsDlse": is_dlse,
                "Data": hash(data),
                "Machines": machines.collect::<Vec<_>>(),
                "States": names,
            })
        });
        json!({ "Alias": text(&of_container["alias"]), "Error": error, "Files": files.collect::<Vec<_>>() })
    }
}

/// A file without its compression, and what that is.
fn unpacked(data: &[u8]) -> (Vec<u8>, DcxType) {
    let (raw, compression) = dcx::unwrap_dcx(data, &ReadOptions::default()).unwrap();
    (raw.into_owned(), compression)
}

fn entries_of(binder: &[u8]) -> Vec<BinderFile> {
    read_file::<Bnd4>(binder).unwrap().0.files
}

/// Compares the answer to a step with that of C#.
fn assert_answer(world: &World, step: &str, mut actual: Value, expected: &Value) {
    let mut expected = expected.clone();
    let files = expected.get_mut("Files").and_then(Value::as_array_mut).into_iter().flatten();
    for (file, actual) in files.zip(actual.get_mut("Files").and_then(Value::as_array_mut).into_iter().flatten()) {
        let file = file.as_object_mut().unwrap();
        if let Some(name) = file.get_mut("Compression") {
            let plain = |name: &Value| name.as_str().unwrap().replace('_', "").to_lowercase();
            *name = plain(name).into();
            actual["Compression"] = plain(&actual["Compression"]).into();
        }
        let Some(Value::Object(comments)) = file.remove("Comments") else { continue };
        let id = world.file(step.split(' ').nth(1).unwrap(), file["Name"].as_str().unwrap());
        let model = world.read(|_, bank| bank.model(id).unwrap().clone());
        for (machine, anchors) in &comments {
            for (anchor, text) in anchors.as_object().unwrap() {
                let block = block(&model, machine, anchor).unwrap();
                assert_eq!(world.comment(block.uid()).as_deref(), text.as_str(), "{step}: {machine}/{anchor}");
            }
        }
    }
    assert_eq!(actual, expected, "{step}");
}

#[test]
fn projects_are_changed_and_saved_as_in_c_sharp() {
    for name in ["binders", "files", "containers", "des", "names"] {
        let case: Case = fixture(name);
        let world = World::of(&case);
        // The files of the game that aren't there. The generator leaves them out, too
        let on_disk = world.files();
        let missing: Vec<_> = world.read(|_, bank| {
            let is_missing =
                |path: &str| ["game", "project"].iter().all(|side| !on_disk.contains_key(&format!("{side}{path}")));
            bank.containers().filter(|container| is_missing(container.path.as_str())).map(|c| c.doc).collect()
        });
        let mut list = None;
        for (index, step) in case.steps.iter().enumerate() {
            let label = format!("{name}, step {index}: {}", step.step);
            let before = world.files();
            let (answer, messages) = world.run(&step.step);
            let after = world.files();
            assert_answer(&world, &step.step, answer, &step.answer);
            // That names can't be read is only logged
            let expected: Vec<_> = step.messages.iter().filter(|message| !message.contains("the names in")).collect();
            assert_eq!(messages.iter().collect::<Vec<_>>(), expected, "{label}");
            list = step.list.as_ref().or(list);
            assert_eq!(&world.list(&missing), list.unwrap(), "{label}");
            assert_eq!(world.unsaved(), step.unsaved, "{label}");

            let written = after.iter().filter(|(path, data)| before.get(*path) != Some(data));
            // An emptied file with comments goes to where other deleted files are
            let c_sharp_name = |path: &str| {
                let deleted = path.strip_prefix("project/.backup/TIME_deleted/.smithbox/Project/ESD/Comments/");
                deleted.map_or(path.to_owned(), |file| {
                    format!(
                        "project/.smithbox/Project/ESD/Comments/.archive/{}TIME.json",
                        file.trim_end_matches(".json")
                    )
                })
            };
            let written: BTreeMap<_, _> = written.map(|(path, data)| (c_sharp_name(path), data)).collect();
            assert!(written.keys().eq(step.written.keys()), "{label}: {:?}", written.keys());
            for ((path, data), expected) in written.iter().zip(step.written.values()) {
                let mut expected = from_base64(expected);
                if path.starts_with("project/.smithbox/Project/ESD/Comments/") && path.ends_with(".json") {
                    expected =
                        String::from_utf8(expected).unwrap().replace('\n', sb_settings::json::NEWLINE).into_bytes();
                }
                assert!(unpacked(data) == unpacked(&expected), "{label}: {path}");
            }
            let gone = before.keys().filter(|path| !after.contains_key(*path));
            assert!(gone.eq(&step.gone), "{label}");
        }
    }
}

#[test]
fn the_files_of_every_game_are_listed_as_in_c_sharp() {
    let digest = |lines: Vec<String>| {
        let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
        format!("{} {}", lines.len(), hash(text.into_bytes()))
    };
    for (name, expected) in fixture::<BTreeMap<String, String>>("lists") {
        let world = World::listed(game_of(&name), []);
        let found = world.read(|_, bank| {
            let is_binder = |container: &Container| if container.is_binder { "True" } else { "False" };
            let order = |container: &Container| format!("{}|{}", container.kind.name(), container.name.to_lowercase());
            let all = |container: &Container| {
                let edd = container.edd.as_ref().map_or("", VfsPath::as_str);
                format!("{}|{}|{}|{edd}", container.path, container.name, is_binder(container))
            };
            let mut files: Vec<_> = bank.containers().map(all).collect();
            files.sort();
            format!("{} {}", digest(bank.containers().map(order).collect()), digest(files))
        });
        assert_eq!(found, expected, "{name}");
    }
}

#[test]
fn bindings() {
    assert_bindings("ed-esd/esd_core", ed_esd::esd_core::register);
}

const M30: &str = "m30_00_00_00.talkesdbnd";

/// What an undo has to bring back.
fn snapshot(project: &Project) -> Vec<String> {
    let bank = project.parts.get::<EsdBank>().unwrap();
    let data = |esd: &EsdModel| hash(esd.to_esd().to_bytes().unwrap());
    let file = |file: &EsdFile| format!("{} {:?}", file.name, file.model().map(data));
    let container = |container: &Container| {
        let files: Vec<_> = bank.files_of(container).map(file).collect();
        format!("{} {:?} {} {files:?}", container.path, container.origin, container.is_reverting)
    };
    bank.containers().map(container).collect()
}

#[test]
fn an_edit_is_one_step() {
    let world = World::named("binders");
    let file = world.open(M30, "t300010");
    let (action, command) = world
        .edit(|project| {
            let action = EsdAction::new(project, file, "ESD_Edit_Name", |esd| {
                let state = state(esd, 1, 0);
                let command = esd.state_mut(state).entry.remove(0);
                esd.command_mut(command).id = 77;
                let copy = esd.clone_state(state);
                esd.insert_state(1, 5, copy, None);
                Ok(command.uid())
            });
            Ok(action?.unwrap())
        })
        .unwrap();
    let doc = world.container(M30);
    let reports = world.edit(|project| Ok(assert_undo(project, HISTORY, Box::new(action), snapshot))).unwrap();
    for changes in [reports.applied, reports.undone, reports.redone] {
        assert_eq!(changes.docs, [doc]);
        let ChangedIds::These(ids) = changes.ids else { panic!("everything") };
        assert!(ids.contains(&file) && ids.contains(&command));
    }

    // Nothing is no step, and what fails changes nothing
    let before = world.read(|project, _| snapshot(project));
    assert!(world.change(file, |_| ()).unwrap().is_none());
    let fails = |esd: &mut Editing| -> Result<()> {
        esd.header_mut().unk70 = 9;
        Err(AppError::refused("no"))
    };
    assert_eq!(world.edit(|project| edit(project, 0, file, "ESD_Edit_Name", fails)).unwrap_err().message, "no");
    assert_eq!(world.read(|project, _| snapshot(project)), before);
    assert_eq!(world.run("undo").1, [""; 0]);
    assert!(world.unsaved().is_empty());

    // An action that was made before another edit doesn't take that one back
    let made = |unk70| {
        world.edit(|project| {
            let change = |esd: &mut Editing| {
                esd.header_mut().unk70 = unk70;
                Ok(())
            };
            Ok(EsdAction::new(project, file, "ESD_Edit_Name", change)?.unwrap().0)
        })
    };
    let (first, second) = (made(1).unwrap(), made(2).unwrap());
    world.edit(|project| project.execute(HISTORY, Box::new(first))).unwrap();
    assert!(world.edit(|project| project.execute(HISTORY, Box::new(second))).is_err());
    let unk70 = || world.read(|_, bank| bank.model(file).unwrap().header.unk70);
    assert_eq!(unk70(), 1);

    // A value that is only shown while the user drags is no part of the next edit
    let shown = made(8).unwrap();
    world.edit(|project| project.live(HISTORY, Box::new(shown))).unwrap();
    assert_eq!(unk70(), 8);
    world.change(file, |esd| esd.header_mut().unk74 = 2).unwrap().unwrap();
    assert_eq!(unk70(), 1);
}

#[test]
fn whole_files_are_undone_in_any_state() {
    let world = World::named("containers");
    world.open(M30, "t300010");
    let steps = [
        "duplicateFile m30_00_00_00.talkesdbnd t300010 t300015",
        "renameFile m30_00_00_00.talkesdbnd t300010 t300011",
        "blankFile m30_00_00_00.talkesdbnd t300099",
        "deleteFile m30_00_00_00.talkesdbnd t300015",
        "duplicate m30_00_00_00.talkesdbnd m98_00_00_00",
        "header m98_00_00_00.talkesdbnd t300011 5",
        "deleteFile m98_00_00_00.talkesdbnd t300011",
        "new m98_00_00_00.talkesdbnd m97_00_00_00 t970000",
        "delete m98_00_00_00.talkesdbnd",
        "delete m31_00_00_00.talkesdbnd",
        "delete m99_00_00_00.talkesdbnd",
    ];
    let state = || (world.read(|project, _| snapshot(project)), world.unsaved());
    let mut states = vec![state()];
    for step in steps {
        assert_eq!(world.run(step).1, [""; 0], "{step}");
        states.push(state());
    }
    for round in 0..2 {
        for (step, before) in steps.iter().zip(&states).rev() {
            assert_eq!(world.run("undo").1, [""; 0], "{round}: {step}");
            assert!(state() == *before, "{round}: undo {step}");
        }
        for (step, after) in steps.iter().zip(&states[1..]) {
            assert_eq!(world.run("redo").1, [""; 0], "{round}: {step}");
            assert!(state() == *after, "{round}: redo {step}");
        }
    }
}

/// Each view has a history of its own, so that a step can be repeated after another view did the same.
#[test]
fn two_views_can_delete_the_same() {
    let world = World::named("containers");
    let file = world.open("m31_00_00_00.talkesdbnd", "t310020");
    // So that it isn't the last one that is refused
    world.run("duplicateFile m31_00_00_00.talkesdbnd t310010 t310030");
    world.run("duplicate c0000 c0001");
    let whole = ["c0001", "m31_00_00_00.talkesdbnd", "m99_00_00_00.talkesdbnd"].map(|name| world.container(name));
    let state = || world.read(|project, _| snapshot(project));
    let undo = |view| world.edit(|project| project.undo(history(view))).unwrap();
    let delete = |what: usize, view| match what {
        0 => world.edit(|project| delete_file(project, view, file)),
        _ => delete_container(&world.cx(), view, whole[what - 1]),
    };
    for what in 0..4 {
        let before = state();
        delete(what, 0).unwrap();
        let after = state();
        assert!(delete(what, 1).is_err() && after != before, "{what}");
        undo(0);
        delete(what, 1).unwrap();
        world.edit(|project| project.redo(history(0))).unwrap();
        assert!(state() == after, "{what}");
        for view in [1, 0] {
            undo(view);
            assert!(state() == before, "{what}: {view}");
        }
    }
    // The states that they are in now aren't known to be those of the files
    let files = world.files();
    assert!(!world.unsaved().is_empty() && world.save().failed.is_empty() && world.unsaved().is_empty());
    assert!(files.keys().all(|path| world.files().contains_key(path)));
}

/// Its steps are gone, so that there are never two containers with one path.
#[test]
fn a_new_container_takes_the_place_of_an_undone_one() {
    let world = World::named("containers");
    let source = world.container("c0000");
    duplicate_container(&world.cx(), 1, source, "c0001").unwrap();
    world.edit(|project| project.undo(history(1))).unwrap();
    let new = duplicate_container(&world.cx(), 0, source, "C0001").unwrap();
    assert!(world.edit(|project| project.redo(history(1))).unwrap().is_none());
    assert_eq!(world.container("c0001"), new);
    assert_eq!(world.run("save").1, [""; 0]);
    assert!(world.files().contains_key("project/chr/C0001.esd.dcx"));
}

#[test]
fn equal_names_keep_their_order() {
    let files = ["project/chr/a/x.esd", "project/chr/b/x.esd"].map(|path| (path, b"no ESD".to_vec()));
    let world = World::listed(ProjectType::DS3, files);
    let docs = || world.read(|_, bank| bank.containers().filter(|c| c.name == "x").map(|c| c.doc).collect::<Vec<_>>());
    let before = docs();
    assert_eq!(before.len(), 2);
    for doc in &before {
        delete_container(&world.cx(), 0, *doc).unwrap();
        world.run("undo");
        assert_eq!(docs(), before);
    }
}

/// C# looks for the unsaved one's file, which isn't there yet.
#[test]
fn a_copy_of_an_unsaved_binder_can_be_saved() {
    let world = World::named("containers");
    world.run("duplicate m30_00_00_00.talkesdbnd m98_00_00_00");
    world.run("duplicate m98_00_00_00.talkesdbnd m96_00_00_00");
    let doc = world.container(M30);
    let elsewhere = world.read(|_, bank| bank.name_used_elsewhere(doc, "T300010").join(" "));
    assert_eq!(elsewhere, "m96_00_00_00.talkesdbnd m98_00_00_00.talkesdbnd");
    assert_eq!(world.run("save").1, [""; 0]);
    let entries = entries_of(&world.files()["project/script/talk/m96_00_00_00.talkesdbnd.dcx"]);
    let names: Vec<_> = entries.iter().filter_map(|entry| entry.name.as_deref()).collect();
    assert!(names.iter().any(|name| name.ends_with(r"\m96_00_00_00\/t300010.esd")), "{names:?}");
}

#[test]
fn new_and_edited_loose_scripts_refuse_a_different_file_on_disk() {
    let world = World::named("containers");
    world.run("duplicate c0000 c0001");
    let path = world.folder.join("project/chr/c0001.esd.dcx");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let before = world.unsaved();
    let competing_write = || {
        fs::write(&path, b"an unrelated file").unwrap();
        let report = world.save();
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(fs::read(&path).unwrap(), b"an unrelated file");
        assert_eq!(world.unsaved(), before);
    };
    competing_write();
    fs::rename(&path, world.folder.join("other.bin")).unwrap();
    assert!(world.save().failed.is_empty());
    let saved = fs::read(&path).unwrap();
    let file = world.open("c0001", "c0001");
    world.change(file, |esd| esd.header_mut().unk70 = 87).unwrap().unwrap();
    competing_write();
    fs::write(&path, &saved).unwrap();
    assert!(world.save().failed.is_empty());
    assert_ne!(fs::read(&path).unwrap(), saved);
    assert!(world.unsaved().is_empty());
}

/// A container that was made and saved is a file, so taking it back has to delete that.
#[test]
fn a_saved_new_container_can_be_taken_back() {
    let world = World::named("containers");
    let (path, deleted) = ("project/chr/c0001.esd.dcx", "project/.backup/TIME_deleted/chr/c0001.esd.dcx");
    world.run("duplicate c0000 c0001");
    world.run("save");
    assert!(world.files().contains_key(path) && world.unsaved().is_empty());
    world.run("undo");
    assert_eq!(world.unsaved(), ["/chr/c0001.esd.dcx"]);
    world.run("redo");
    world.run("save");
    assert!(world.files().contains_key(path) && world.unsaved().is_empty());
    world.run("undo");
    world.run("save");
    assert!(!world.files().contains_key(path) && world.files().contains_key(deleted));
    // The name is free again, and the step is gone
    assert!(world.edit(|project| project.redo(HISTORY)).unwrap().is_none());
    assert_eq!(world.run("duplicate c0000 c0001").1, [""; 0]);
}

fn hook(world: &World, run: impl Fn(&str) -> Result<()> + Send + Sync + 'static) {
    world.read(|project, _| {
        let files = &project.parts.get::<ProjectModel>().unwrap().files;
        files.before_write(move |written| written.iter().try_for_each(|(path, _)| run(path.as_str())));
    });
}

fn redirect(world: &World) -> std::path::PathBuf {
    let folder = world.folder.join("recovered");
    world.read(|project, _| project.parts.get::<ProjectModel>().unwrap().files.redirect_writes(&folder).unwrap());
    folder
}

#[test]
fn recovery_keeps_pending_comments_even_if_the_live_file_changed_or_is_damaged() {
    for (live, replacement) in [(b"{ broken".as_slice(), "mine"), (b"{}", "")] {
        let world = World::named("binders");
        let path = world.folder.join(COMMENTS);
        fs::write(&path, br#"{"t300010":{"1":{"0":"one"}}}"#).unwrap();
        let file = world.open(M30, "t300010");
        let block = world.block(file, "1", "0");
        world.edit(|project| change_comment(project, block, replacement)).unwrap().unwrap();
        fs::write(&path, live).unwrap();
        let folder = redirect(&world);
        assert!(world.save().failed.is_empty());
        assert!(world.unsaved().is_empty());
        let recovered = folder.join(COMMENTS.strip_prefix("project/").unwrap());
        let json: Value = serde_json::from_slice(&fs::read(&recovered).unwrap()).unwrap();
        let expected = if replacement.is_empty() { json!({}) } else { json!({"t300010":{"1":{"0":"mine"}}}) };
        assert_eq!(json, expected);
        assert_eq!(fs::read(path).unwrap(), live);
        assert!(!recovered.with_extension("json.bak").exists());
    }
}

#[test]
fn recovery_can_create_a_new_script_without_replacing_a_live_copy() {
    let world = World::named("containers");
    world.run("duplicate c0000 c0001");
    let path = world.folder.join("project/chr/c0001.esd.dcx");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"external").unwrap();
    let folder = redirect(&world);
    assert!(world.save().failed.is_empty());
    let copy = fs::read(folder.join("chr/c0001.esd.dcx")).unwrap();
    assert!(!copy.is_empty());
    assert_ne!(copy, b"external");
    assert_eq!(fs::read(path).unwrap(), b"external");
}

#[test]
fn recovery_saves_edited_loose_scripts_even_if_the_project_changed() {
    let world = World::named("containers");
    world.run("duplicate c0000 c0001");
    assert!(world.save().failed.is_empty());
    let path = world.folder.join("project/chr/c0001.esd.dcx");
    let initial = fs::read(&path).unwrap();
    let file = world.open("c0001", "c0001");
    world.change(file, |esd| esd.header_mut().unk70 = 87).unwrap().unwrap();
    fs::write(&path, b"external").unwrap();
    let folder = redirect(&world);
    assert!(world.save().failed.is_empty());
    assert_ne!(fs::read(folder.join("chr/c0001.esd.dcx")).unwrap(), initial);
    assert_eq!(fs::read(path).unwrap(), b"external");
}

#[test]
fn recovery_of_changed_script_bytes_requires_the_original_member_identities() {
    for renamed in [true, false] {
        let world = World::named("binders");
        let mut binder = read_file::<Bnd4>(&world.files()[&format!("game/{TALK}")]).unwrap().0;
        let path = world.folder.join("project").join(TALK);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        binder.files.truncate(1);
        fs::write(&path, binder.to_bytes().unwrap()).unwrap();
        let file = world.open(M30, "t300010");
        world.change(file, |esd| esd.header_mut().unk70 = 5).unwrap().unwrap();
        if renamed {
            binder.files[0].name = Some("t300011.esd".to_owned());
        }
        let mut other = read_file::<Esd>(&binder.files[0].bytes).unwrap().0;
        other.unk70 = 8;
        binder.files[0].bytes = other.to_bytes().unwrap();
        let external = binder.to_bytes().unwrap();
        fs::write(&path, &external).unwrap();
        let copy = redirect(&world).join(TALK);
        let report = world.save();
        assert_eq!(fs::read(&path).unwrap(), external);
        if renamed {
            assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
            assert!(!copy.exists());
        } else {
            assert!(report.failed.is_empty());
            let entries = entries_of(&fs::read(copy).unwrap());
            assert_eq!(read_file::<Esd>(&entries[0].bytes).unwrap().0.unk70, 5);
        }
    }
}

fn two_scripts(unreadable: Option<&[u8]>) -> (World, std::path::PathBuf, u32, u32) {
    let world = World::named("binders");
    let path = world.folder.join("project").join(TALK);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut binder = read_file::<Bnd4>(&world.files()[&format!("game/{TALK}")]).unwrap().0;
    binder.files.truncate(1);
    let mut sibling = binder.files[0].clone();
    sibling.id += 1;
    sibling.name = Some("t300012.esd".to_owned());
    binder.files.push(sibling);
    if let Some(bytes) = unreadable {
        binder.files[0].bytes = bytes.to_vec();
    }
    fs::write(&path, binder.to_bytes().unwrap()).unwrap();
    let file = world.open(M30, "t300010");
    let sibling = world.open(M30, "t300012");
    (world, path, file, sibling)
}

#[test]
fn recovery_preserves_a_newer_sibling_that_has_no_local_changes() {
    for (after_save, undo) in [(false, false), (true, false), (false, true), (true, true)] {
        let (world, path, file, sibling) = two_scripts(None);
        if after_save || undo {
            world.change(sibling, |esd| esd.header_mut().unk70 = 4).unwrap().unwrap();
        }
        if after_save {
            assert!(world.save().failed.is_empty());
        }
        if undo {
            world.edit(|project| project.undo(HISTORY)).unwrap().unwrap();
            if after_save {
                world.edit(|project| project.redo(HISTORY)).unwrap().unwrap();
            }
        }
        world.change(file, |esd| esd.header_mut().unk70 = 5).unwrap().unwrap();
        let mut binder = read_file::<Bnd4>(&fs::read(&path).unwrap()).unwrap().0;
        let mut other = read_file::<Esd>(&binder.files[1].bytes).unwrap().0;
        other.unk70 = 8;
        let newer = other.to_bytes().unwrap();
        binder.files[1].bytes.clone_from(&newer);
        let live = binder.to_bytes().unwrap();
        fs::write(&path, &live).unwrap();
        let copy = redirect(&world).join(TALK);
        assert!(world.save().failed.is_empty());
        assert_eq!(fs::read(&path).unwrap(), live);
        let recovered = entries_of(&fs::read(copy).unwrap());
        assert_eq!(read_file::<Esd>(&recovered[0].bytes).unwrap().0.unk70, 5);
        assert_eq!(recovered[1].bytes, newer);
    }
}

fn recover_undone_deletion(replace: bool, unreadable: Option<&[u8]>) {
    let (world, path, file, _) = two_scripts(unreadable);
    if unreadable.is_none() {
        world.change(file, |esd| esd.header_mut().unk70 = 5).unwrap().unwrap();
        assert!(world.save().failed.is_empty());
    }
    world.edit(|project| delete_file(project, 0, file)).unwrap();
    if replace {
        let container = world.container(M30);
        world.edit(|project| add_blank_file(project, 0, container, "t300010")).unwrap();
    }
    assert!(world.save().failed.is_empty());
    if replace {
        world.edit(|project| project.undo(HISTORY)).unwrap().unwrap();
    }
    world.edit(|project| project.undo(HISTORY)).unwrap().unwrap();
    assert_eq!(world.file(M30, "t300010"), file);
    assert!(!world.unsaved().is_empty());

    let before = fs::read(&path).unwrap();
    if unreadable.is_some() {
        // A normal save cannot restore an unreadable entry, including over a
        // different script with the same name. Recovery can still keep its bytes.
        assert_eq!(world.save().failed.len(), 1);
        assert!(!world.unsaved().is_empty());
        assert_eq!(fs::read(&path).unwrap(), before);
    }
    let mut binder = read_file::<Bnd4>(&before).unwrap().0;
    assert_eq!(binder.files.len(), if replace { 2 } else { 1 });
    if replace {
        assert_ne!(read_file::<Esd>(&binder.files[0].bytes).unwrap().0.unk70, 5);
    }
    // An independent edit to the other script must survive the restore.
    let sibling = binder.files.last_mut().unwrap();
    let mut other = read_file::<Esd>(&sibling.bytes).unwrap().0;
    other.unk70 = 8;
    let newer = other.to_bytes().unwrap();
    sibling.bytes.clone_from(&newer);
    let live = binder.to_bytes().unwrap();
    fs::write(&path, &live).unwrap();
    let copy = redirect(&world).join(TALK);
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    assert!(world.unsaved().is_empty());
    assert_eq!(fs::read(path).unwrap(), live);
    let restored = entries_of(&fs::read(copy).unwrap());
    assert_eq!(restored.len(), 2);
    match unreadable {
        Some(bytes) => assert_eq!(restored[0].bytes, bytes),
        None => assert_eq!(read_file::<Esd>(&restored[0].bytes).unwrap().0.unk70, 5),
    }
    assert_eq!(restored[1].bytes, newer);
}

#[test]
fn recovery_restores_a_script_after_undo_of_a_saved_deletion() {
    recover_undone_deletion(false, None);
}

#[test]
fn recovery_restores_the_original_script_after_undo_of_a_same_name_replacement() {
    recover_undone_deletion(true, None);
}

#[test]
fn recovery_restores_undecodable_bytes_after_undo_of_a_saved_deletion_or_replacement() {
    recover_undone_deletion(false, Some(b"unknown ESD format"));
    recover_undone_deletion(true, Some(b"unknown ESD format"));
}

#[test]
fn recovery_wont_claim_a_planned_deletion_was_safely_copied() {
    let world = World::named("containers");
    let doc = world.container("m99_00_00_00.talkesdbnd");
    let path = world.folder.join("project/script/talk/m99_00_00_00.talkesdbnd.dcx");
    let before = fs::read(&path).unwrap();
    delete_container(&world.cx(), 0, doc).unwrap();
    let _folder = redirect(&world);
    let report = world.save();
    assert_eq!(report.failed.len(), 1);
    assert!(!world.unsaved().is_empty());
    assert_eq!(fs::read(path).unwrap(), before);
}

#[cfg(unix)]
#[test]
fn recovery_copy_of_damaged_comments_is_rechecked_before_publication() {
    let world = World::named("binders");
    let path = world.folder.join(COMMENTS);
    let copy = world.folder.join(format!("{COMMENTS}.bak"));
    fs::write(&path, b"{ broken").unwrap();
    let file = world.open(M30, "t300010");
    let block = world.block(file, "1", "0");
    let original = path.clone();
    hook(&world, move |written| {
        if written.ends_with(".json") {
            fs::rename(&copy, copy.with_extension("old")).unwrap();
            std::os::unix::fs::symlink(&original, &copy).unwrap();
        }
        Ok(())
    });
    assert!(set_comment(&world.cx(), block, "mine").is_err());
    assert_eq!(fs::read(&path).unwrap(), b"{ broken");
    assert!(!world.unsaved().is_empty());
}

#[test]
fn delete_and_revert_leave_replaced_project_files_in_place() {
    for (map, already_open) in [("m31_00_00_00.talkesdbnd", true), ("m99_00_00_00.talkesdbnd", false)] {
        let world = World::named("containers");
        let doc = world.container(map);
        if already_open {
            open(&world.cx(), doc).unwrap();
        }
        let path = world.folder.join(format!("project/script/talk/{map}.dcx"));
        let before = fs::read(&path).unwrap();
        delete_container(&world.cx(), 0, doc).unwrap();
        fs::write(&path, b"replacement").unwrap();
        let report = world.save();
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(fs::read(&path).unwrap(), b"replacement");
        assert!(!world.unsaved().is_empty());
        fs::write(&path, before).unwrap();
        assert!(world.save().failed.is_empty());
        assert!(!path.exists() && world.unsaved().is_empty());
    }
}

#[test]
fn a_late_binder_replacement_is_not_overwritten_and_the_edit_can_be_saved_again() {
    let world = World::named("binders");
    let file = world.open(M30, "t300010");
    world.change(file, |esd| esd.header_mut().unk70 = 5).unwrap().unwrap();
    let mut binder = read_file::<Bnd4>(&world.files()[&format!("game/{TALK}")]).unwrap().0;
    binder.files.push(BinderFile {
        id: 999,
        name: Some("other.txt".into()),
        bytes: b"kept".to_vec(),
        ..Default::default()
    });
    let disk = world.folder.join("project").join(TALK);
    fs::create_dir_all(disk.parent().unwrap()).unwrap();
    let incoming = binder.to_bytes().unwrap();
    let copy = incoming.clone();
    hook(&world, move |path| {
        if path.trim_start_matches('/') == TALK {
            fs::write(&disk, &copy).unwrap();
        }
        Ok(())
    });
    let report = world.save();
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(world.files()[&format!("project/{TALK}")], incoming);
    assert_eq!(world.unsaved(), [format!("/{TALK}")]);
    hook(&world, |_| Ok(()));
    assert!(world.save().failed.is_empty());
    let entries = entries_of(&world.files()[&format!("project/{TALK}")]);
    assert_eq!(entries.iter().find(|e| e.id == 999).unwrap().bytes, b"kept");
    assert_eq!(read_file::<Esd>(&entries[0].bytes).unwrap().0.unk70, 5);
}

#[test]
fn what_changes_during_a_save() {
    let world = World::named("binders");
    let file = world.open(M30, "t300010");
    let set = |unk70| world.change(file, |esd| esd.header_mut().unk70 = unk70).unwrap().unwrap();
    set(5);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (host, id, messages, doc) = (Arc::downgrade(&world.host), world.id, seen.clone(), world.container(M30));
    world.run("duplicate m31_00_00_00.talkesdbnd m31_00_00_01");
    hook(&world, move |path| {
        if path != "/script/talk/m30_00_00_00.talkesdbnd.dcx" {
            return Ok(());
        }
        let host = host.upgrade().unwrap();
        // Whether a container has a file isn't known now, but what is in one can be edited
        let undone = host.edit_project(id, |project| project.undo(HISTORY));
        messages.lock().unwrap().push(undone.unwrap_err().message);
        host.edit_project(id, |project| {
            add_blank_file(project, 0, doc, "t300098")?;
            project.undo(HISTORY)?;
            edit(project, 0, file, "ESD_Edit_Name", |esd| {
                esd.header_mut().unk70 = 6;
                Ok(())
            })
        })?;
        Ok(())
    });
    assert!(world.save().failed.is_empty());
    assert_eq!(*seen.lock().unwrap(), [world.text("ESD_Core_Being_Saved")]);
    assert_eq!(world.unsaved(), [format!("/{TALK}")]);
    let unk70 = |world: &World| {
        let raw = &world.files()[&format!("project/{TALK}")];
        let entry = entries_of(raw).swap_remove(0);
        read_file::<Esd>(&entry.bytes).unwrap().0.unk70
    };
    assert_eq!(unk70(&world), 5, "the state when the save began");
    world.run("undo");
    assert!(world.unsaved().is_empty(), "undone back to what was saved");
    hook(&world, |_| Ok(()));
    world.run("redo");
    world.save();
    assert_eq!(unk70(&world), 6);
}

#[test]
fn a_save_that_fails_leaves_everything_as_it_was() {
    let world = World::named("containers");
    world.open("m31_00_00_00.talkesdbnd", "t310010");
    for step in ["header m31_00_00_00.talkesdbnd t310010 5", "delete m99_00_00_00.talkesdbnd"] {
        assert_eq!(world.run(step).1, [""; 0]);
    }
    let path = world.folder.join("project/script/talk/m31_00_00_00.talkesdbnd.dcx");
    let good = fs::read(&path).unwrap();

    // It isn't a binder any more, so its other files would be lost
    fs::write(&path, b"nothing").unwrap();
    let report = world.save();
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].name, "/script/talk/m31_00_00_00.talkesdbnd.dcx");
    assert_eq!(world.unsaved(), ["/script/talk/m31_00_00_00.talkesdbnd.dcx"]);
    assert_eq!(fs::read(&path).unwrap(), b"nothing");

    fs::write(&path, good).unwrap();
    assert!(world.save().failed.is_empty());
    assert!(world.unsaved().is_empty());
}

#[test]
fn a_file_that_cannot_be_read_says_so_each_time() {
    let world = World::named("binders");
    let broken = world.container("m32_00_00_00.talkesdbnd");
    let first = open(&world.cx(), broken).unwrap_err();
    assert!(first.details.is_some());
    assert_eq!(open(&world.cx(), broken).unwrap_err(), first);
    assert_eq!(world.run("duplicate m32_00_00_00.talkesdbnd m32_00_00_01").1, [first.message]);
    // One that is in a binder can't be changed, or renamed, but the binder keeps it
    let entry = world.open(M30, "t300030");
    let error = world.change(entry, |_| ()).unwrap_err();
    assert!(error.message.contains("t300030.esd"));
    assert!(world.edit(|project| rename_file(project, 0, entry, "t300031")).is_err());
    let unread = |files: &BTreeMap<String, Vec<u8>>, side: &str| {
        let mut entries = entries_of(&files[&format!("{side}/{TALK}")]);
        entries.retain(|entry| entry.name.as_ref().unwrap().ends_with("t300030.esd"));
        entries.pop().unwrap().bytes
    };
    world.run("header m30_00_00_00.talkesdbnd t300010 5");
    assert!(world.save().failed.is_empty());
    assert_eq!(unread(&world.files(), "project"), unread(&world.files(), "game"));

    // Loading everything again tries it again
    EsdEditor.load(&world.cx()).unwrap();
    assert!(open(&world.cx(), broken).is_err(), "another document now");
    assert_eq!(world.run("open m32_00_00_00.talkesdbnd").1.len(), 1);

    // A loose one is all that a copy would have
    let world = World::named("names");
    let error = world.run("open ai100000").1;
    assert_eq!(world.run("duplicate ai100000 ai100001").1, error);
    assert!(world.unsaved().is_empty());
}

#[test]
fn comments_stay_with_their_blocks() {
    let world = World::named("binders");
    let file = world.open(M30, "t300020");
    let block = world.block(file, "1", "0/c0");
    set_comment(&world.cx(), block, "moved").unwrap();
    let on_disk = |world: &World| serde_json::from_slice::<Value>(&world.files()[COMMENTS]).unwrap();
    assert_eq!(on_disk(&world)["t300020"]["1"]["0/c0"], "moved", "written at once");

    // C# would leave it at the first place, where another block is now
    world
        .change(file, |esd| {
            let state = state(esd, 1, 0);
            let conditions = &mut esd.state_mut(state).conditions;
            let first = conditions.remove(0);
            conditions.push(first);
        })
        .unwrap();
    world.run("renameFile m30_00_00_00.talkesdbnd t300020 t300021");
    assert_eq!(on_disk(&world)["t300020"]["1"]["0/c0"], "moved", "it still fits the file that is saved");
    world.save();
    let saved = on_disk(&world);
    assert!(saved["t300020"].is_null() && saved["t300021"]["1"]["0/c0"].is_null());
    let last = world.read(|_, bank| bank.model(file).map(|esd| esd[state(esd, 1, 0)].conditions.len() - 1)).unwrap();
    assert_eq!(saved["t300021"]["1"][format!("0/c{last}")], "moved");

    // One of a container that is unsaved waits for it, also when the container is as saved again
    world.run("header m30_00_00_00.talkesdbnd t300010 5");
    set_comment(&world.cx(), block, "waits").unwrap();
    assert!(on_disk(&world) == saved);
    world.run("undo");
    assert_eq!(world.unsaved(), [format!("/{TALK}")]);
    let before = world.files();
    assert!(world.save().failed.is_empty());
    assert_eq!(on_disk(&world)["t300021"]["1"][format!("0/c{last}")], "waits");
    let written: Vec<_> = world.files().into_iter().filter(|(path, data)| before.get(path) != Some(data)).collect();
    assert_eq!(written.len(), 1, "only the comments");
    assert!(world.unsaved().is_empty());

    // Set, and set back before the save
    world.run("header m30_00_00_00.talkesdbnd t300010 5");
    set_comment(&world.cx(), block, "other").unwrap();
    set_comment(&world.cx(), block, "waits").unwrap();
    world.save();
    assert!(world.unsaved().is_empty());

    // The same text again is no change
    world.run("header m30_00_00_00.talkesdbnd t300010 6");
    set_comment(&world.cx(), block, "waits ").unwrap();
    world.run("undo");
    assert!(world.unsaved().is_empty());
    assert!(set_comment(&world.cx(), u32::MAX, "x").is_err());
}

#[test]
fn a_comment_that_is_set_during_a_save_is_written_after_it() {
    let world = World::named("binders");
    let file = world.open(M30, "t300010");
    let block = world.block(file, "1", "0/entry/0");
    let (host, id, seen) = (Arc::downgrade(&world.host), world.id, Arc::new(Mutex::new(None)));
    let thread = seen.clone();
    hook(&world, move |path| {
        if !path.ends_with(".dcx") {
            return Ok(());
        }
        let cx = TaskContext::detached(&host.upgrade().unwrap(), Some(id));
        *thread.lock().unwrap() = Some(std::thread::spawn(move || set_comment(&cx, block, "during")));
        let is_set = |project: &Project| {
            let bank = project.parts.get::<EsdBank>()?;
            Ok(bank.file(file).is_some_and(|file| file.comment(block).is_some()))
        };
        while !host.upgrade().unwrap().read_project(id, is_set)? {
            std::thread::yield_now();
        }
        Ok(())
    });
    world.run("header m30_00_00_00.talkesdbnd t300010 5");
    world.save();
    seen.lock().unwrap().take().unwrap().join().unwrap().unwrap();
    let comments: Value = serde_json::from_slice(&world.files()[COMMENTS]).unwrap();
    assert_eq!(comments["t300010"]["1"]["0/entry/0"], "during");
    assert!(world.unsaved().is_empty());
}

#[test]
fn a_lost_comment_gives_way_to_a_new_one() {
    let world = World::named("binders");
    let file = world.open(M30, "t300010");
    let tenth = world.change(file, |esd| {
        let state = state(esd, 1, 0);
        let mut new = || esd.add_condition(Condition::default());
        let conditions: Vec<_> = (2..10).map(|_| new()).collect();
        esd.state_mut(state).conditions.extend(&conditions);
        conditions[7].uid()
    });
    let tenth = tenth.unwrap().unwrap();
    for (text, written) in [("mine", "mine"), ("", "lost")] {
        set_comment(&world.cx(), tenth, text).unwrap();
        world.save();
        let comments: Value = serde_json::from_slice(&world.files()[COMMENTS]).unwrap();
        assert_eq!(comments["t300010"]["1"]["0/c9"], written);
    }
}

#[test]
fn damaged_comments_are_kept_beside_the_new_ones() {
    let world = World::named("binders");
    fs::write(world.folder.join(COMMENTS), "{ \"t300010\": ").unwrap();
    let file = world.open(M30, "t300010");
    let block = world.block(file, "1", "0");
    assert!(world.read(|_, bank| bank.file(file).unwrap().comment(block).is_none()));
    world.run("header m30_00_00_00.talkesdbnd t300010 5");
    world.save();
    assert_eq!(fs::read(world.folder.join(COMMENTS)).unwrap(), b"{ \"t300010\": ", "there is nothing to write");
    set_comment(&world.cx(), block, "new").unwrap();
    let files = world.files();
    assert_eq!(files[&format!("{COMMENTS}.bak")], b"{ \"t300010\": ");
    let comments: Value = serde_json::from_slice(&files[COMMENTS]).unwrap();
    assert_eq!(comments, json!({ "t300010": { "1": { "0": "new" } } }));

    // The oldest is the one that the user wrote
    fs::write(world.folder.join(COMMENTS), "{ again").unwrap();
    set_comment(&world.cx(), block, "newer").unwrap();
    assert_eq!(world.files()[&format!("{COMMENTS}.bak")], b"{ \"t300010\": ");
    assert_eq!(world.files()[&format!("{COMMENTS}.bak.1")], b"{ again");
}

#[cfg(unix)]
#[test]
fn a_link_to_the_damaged_comments_is_not_a_recovery_copy() {
    let world = World::named("binders");
    let path = world.folder.join(COMMENTS);
    fs::write(&path, "{ broken").unwrap();
    let copy = world.folder.join(format!("{COMMENTS}.bak"));
    std::os::unix::fs::symlink(&path, &copy).unwrap();
    let file = world.open(M30, "t300010");
    let block = world.block(file, "1", "0");
    assert!(set_comment(&world.cx(), block, "new").is_err());
    assert_eq!(fs::read(&path).unwrap(), b"{ broken");
    assert!(!world.unsaved().is_empty());
    fs::rename(&copy, world.folder.join("link")).unwrap();
    assert!(world.save().failed.is_empty());
    assert_eq!(fs::read(copy).unwrap(), b"{ broken");
    let json: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(json["t300010"]["1"]["0"], "new");
}

#[test]
fn a_damaged_comments_file_waits_if_its_copy_is_replaced_during_save() {
    let world = World::named("binders");
    let path = world.folder.join(COMMENTS);
    fs::write(&path, b"{ broken").unwrap();
    let file = world.open(M30, "t300010");
    let block = world.block(file, "1", "0");
    let backup = world.folder.join(format!("{COMMENTS}.bak"));
    hook(&world, move |written| {
        if written.ends_with(".json") {
            fs::write(&backup, b"another copy").unwrap();
        }
        Ok(())
    });
    assert_eq!(set_comment(&world.cx(), block, "new").unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(fs::read(&path).unwrap(), b"{ broken");
    assert!(!world.unsaved().is_empty());
    hook(&world, |_| Ok(()));
    assert!(world.save().failed.is_empty());
    assert_eq!(world.files()[&format!("{COMMENTS}.bak")], b"another copy");
    assert_eq!(world.files()[&format!("{COMMENTS}.bak.1")], b"{ broken");
    let json: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(json["t300010"]["1"]["0"], "new");
}

#[test]
fn a_later_comments_file_survives_an_edit_and_a_retry_uses_the_original_anchors() {
    let world = World::named("binders");
    let file = world.open(M30, "t300010");
    let block = world.block(file, "1", "0");
    let path = world.folder.join(COMMENTS);
    let before = fs::read(&path).unwrap();
    let external = br#"{"t300010":{"1":{"0":"their change"}}}"#;
    fs::write(&path, external).unwrap();
    let error = set_comment(&world.cx(), block, "mine").unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(fs::read(&path).unwrap(), external);
    assert_eq!(world.comment(block).as_deref(), Some("mine"));
    assert!(!world.unsaved().is_empty());
    fs::write(&path, before).unwrap();
    assert!(world.save().failed.is_empty());
    let json: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(json["t300010"]["1"]["0"], "mine");
    assert!(world.unsaved().is_empty());
}

fn assert_comment_status(world: &World, changed: bool) {
    let doc = world.container(M30);
    let list = world.call("esd/containers", Value::Null);
    let container = list["containers"].as_array().unwrap().iter().find(|info| info["container"] == doc.0).unwrap();
    assert_eq!(container["isUnsaved"], changed);
    world.read(|project, _| {
        let files = project.shared.list_source("esd/view-files").unwrap();
        let rows = files.rows(project, &json!({ "view": 0 }), &[doc.0]).unwrap();
        assert_eq!(rows[0].cells[4], if changed { "*" } else { "" });
    });
    let expected: Vec<_> = changed.then(|| format!("/{TALK}")).into_iter().collect();
    assert_eq!(world.unsaved(), expected);
}

#[test]
fn reverting_a_failed_comment_edit_clears_the_conflict_without_replacing_the_external_file() {
    let world = World::named("binders");
    let file = world.open(M30, "t300010");
    let block = world.block(file, "1", "0");
    let original = world.comment(block).unwrap();
    let external = br#"{"t300010":{"1":{"0":"their change"}}}"#;
    let path = world.folder.join(COMMENTS);
    fs::write(&path, external).unwrap();
    assert_eq!(set_comment(&world.cx(), block, "mine").unwrap_err().code, ErrorCode::Conflict);
    assert_comment_status(&world, true);
    set_comment(&world.cx(), block, &original).unwrap();
    assert_comment_status(&world, false);
    assert_eq!(world.save(), SaveReport::default());
    assert_eq!(fs::read(path).unwrap(), external);
}

#[test]
fn reverting_a_failed_comment_edit_leaves_a_damaged_file_in_place() {
    let world = World::named("binders");
    fs::write(world.folder.join(COMMENTS), "{ damaged").unwrap();
    let file = world.open(M30, "t300010");
    let block = world.block(file, "1", "0");
    let before = world.files();
    hook(&world, |_| Err(AppError::refused("no backup")));
    assert_eq!(set_comment(&world.cx(), block, "mine").unwrap_err().code, ErrorCode::Refused);
    assert_comment_status(&world, true);
    hook(&world, |_| Ok(()));
    set_comment(&world.cx(), block, "").unwrap();
    assert_comment_status(&world, false);
    assert_eq!(world.save(), SaveReport::default());
    assert_eq!(world.files(), before);
}

#[test]
fn removing_the_last_comment_does_not_remove_an_external_edit() {
    let world = World::named("binders");
    let path = world.folder.join(COMMENTS);
    let one = br#"{"t300010":{"1":{"0":"one"}}}"#;
    fs::write(&path, one).unwrap();
    let file = world.open(M30, "t300010");
    let block = world.block(file, "1", "0");
    let external = br#"{"t300010":{"1":{"0":"two"}}}"#;
    fs::write(&path, external).unwrap();
    let error = set_comment(&world.cx(), block, "").unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(fs::read(&path).unwrap(), external);
    fs::write(&path, one).unwrap();
    assert!(world.save().failed.is_empty());
    assert!(!path.exists() && world.unsaved().is_empty());
}

/// They were moved, so the file is wrong until it is written.
#[test]
fn comments_that_could_not_be_written_are_tried_again() {
    let world = World::named("binders");
    let file = world.open(M30, "t300010");
    world.run("removeEntry m30_00_00_00.talkesdbnd t300010 1 0 0");
    hook(&world, |path| match path.contains("/Comments/") {
        true => Err(AppError::refused("no")),
        false => Ok(()),
    });
    let old = world.files().remove(COMMENTS);
    let report = world.save();
    assert!(report.failed.is_empty() && report.warnings.len() == 1);
    assert_eq!(world.unsaved(), [format!("/{TALK}")]);
    let block = world.block(file, "1", "1");
    assert_eq!(set_comment(&world.cx(), block, "x").unwrap_err().code, ErrorCode::Refused);
    hook(&world, |_| Ok(()));
    assert_eq!(world.save(), SaveReport { saved: vec![format!("/{}", &COMMENTS[8..])], ..SaveReport::default() });
    assert!(world.files().remove(COMMENTS) != old && world.unsaved().is_empty());

    set_comment(&world.cx(), block, "").unwrap();
    let moved = world.files().remove(COMMENTS);
    world.run("undo");
    world.save();
    assert!(world.files().remove(COMMENTS) != moved, "moved back");
}

/// Conditions as no game has them, but a damaged file can.
#[test]
fn conditions_that_never_end_can_be_saved() {
    let world = World::named("binders");
    let file = world.open(M30, "t300020");
    const DEPTH: usize = 100_000;
    let (deepest, shared) = world
        .change(file, |esd| {
            let state = state(esd, 1, 0);
            let deepest = esd.add_condition(Condition::default());
            let mut top = deepest;
            for _ in 1..DEPTH {
                top = esd.add_condition(Condition { subconditions: vec![top], ..Condition::default() });
            }
            // Each holds the next one twice, so that 2^64 ways lead to the last
            let last = esd.add_condition(Condition::default());
            let mut shared = last;
            for _ in 0..64 {
                shared = esd.add_condition(Condition { subconditions: vec![shared; 2], ..Condition::default() });
            }
            esd.state_mut(state).conditions = vec![top, shared];
            (deepest.uid(), last.uid())
        })
        .unwrap()
        .unwrap();
    set_comment(&world.cx(), deepest, "deep").unwrap();
    set_comment(&world.cx(), shared, "shared").unwrap();
    assert!(world.save().failed.is_empty());
    let comments: Value = serde_json::from_slice(&world.files()[COMMENTS]).unwrap();
    let anchors = comments["t300020"]["1"].as_object().unwrap();
    assert_eq!(anchors[&format!("0{}", "/c0".repeat(DEPTH))], "deep");
    assert_eq!(anchors[&format!("0/c1{}", "/c0".repeat(64))], "shared");

    EsdEditor.load(&world.cx()).unwrap();
    let file = world.open(M30, "t300020");
    let block = world.block(file, "1", &format!("0{}", "/c0".repeat(DEPTH)));
    assert_eq!(world.comment(block).as_deref(), Some("deep"));

    // One that holds itself
    let own = world
        .change(file, |esd| {
            let own = esd.add_condition(Condition::default());
            esd.condition_mut(own).subconditions.push(own);
            let state = state(esd, 1, 0);
            esd.state_mut(state).conditions.push(own);
            own.uid()
        })
        .unwrap()
        .unwrap();
    set_comment(&world.cx(), own, "itself").unwrap();
    assert!(world.save().failed.is_empty());
    EsdEditor.load(&world.cx()).unwrap();
    let file = world.open(M30, "t300020");
    assert_eq!(world.comment(world.block(file, "1", "0/c2/c0/c0")).as_deref(), Some("itself"));
}

/// Demon's Souls can't hold a file of a later game, but what is wrong with one already doesn't stop an edit.
#[test]
fn only_new_problems_are_refused_for_demons_souls() {
    let call = |world: &World| {
        let file = world.open(M30, "t300010");
        world.change(file, |esd| {
            let command = esd.add_command(Command::new(6, 0x7fff_ffff, Vec::new()));
            let state = state(esd, 1, 0);
            esd.state_mut(state).entry.push(command);
        })
    };
    let path = format!("project/{TALK}");
    let later = World::named("binders");
    call(&later).unwrap();
    later.save();
    let data = later.files().remove(&path).unwrap();

    let world = World::listed(ProjectType::DES, [(&*path, data.clone())]);
    let file = world.open(M30, "t300010");
    assert!(world.change(file, |esd| esd.header_mut().unk70 = 5).unwrap().is_some());
    let before = world.read(|_, bank| bank.model(file).unwrap().clone());
    assert_eq!(call(&world).unwrap_err().code, ErrorCode::Refused);
    assert!(Arc::ptr_eq(&before, &world.read(|_, bank| bank.model(file).unwrap().clone())));
    // It can't be written, and stays as it is
    let report = world.save();
    assert!(report.saved.is_empty() && report.failed.len() == 1, "{report:?}");
    assert!(world.files()[&path] == data);
    assert_eq!(world.unsaved(), [format!("/{TALK}")]);
}

/// The user's names are kept in the project, by the names that the lists show. Every ESD has its own machine 1.
#[test]
fn names_are_given_and_taken_away() {
    let world = World::named("binders");
    ProjectEditor.load(&world.cx()).unwrap();
    let file = world.open(M30, "t300010");
    let container = world.container(M30);
    let names = || {
        let containers = world.call("esd/containers", Value::Null)["containers"].take();
        let is_this = |info: &&Value| info["container"] == container.0;
        let files = world.call("esd/files", json!({ "container": container }));
        let machines = world.call("esd/machines", json!({ "file": file }));
        // The page asks again after a change of the aliases
        assert_eq!(files["docs"].as_array().unwrap().len(), 2);
        assert_eq!(machines["docs"].as_array().unwrap().len(), 2);
        let machine = machines["machines"].as_array().unwrap().iter().find(|info| info["id"] == "1").unwrap();
        json!([
            containers.as_array().unwrap().iter().find(is_this).unwrap()["alias"],
            files["files"][0]["alias"],
            machine["name"]
        ])
    };
    let before = names();
    let set = |of: Value, name: &str| world.call_task("esd/alias/set", json!({ "of": of, "name": name }));
    set(json!({ "kind": "Container", "container": container }), "a map");
    set(json!({ "kind": "File", "file": file }), " a merchant ");
    set(json!({ "kind": "Machine", "file": file, "machine": "1" }), "talks");
    assert_eq!(names(), json!(["a map", "a merchant", "talks"]));
    let written: Vec<_> = world.files().into_keys().filter(|path| path.contains("/Aliases/")).collect();
    let path = |name: &str| format!("project/.smithbox/Assets/Aliases/{name}.json");
    assert_eq!(written, [path("EsdFiles"), path("EsdMachines")]);
    assert!(world.unsaved().is_empty());

    set(json!({ "kind": "Container", "container": container }), "");
    set(json!({ "kind": "File", "file": file }), "");
    set(json!({ "kind": "Machine", "file": file, "machine": "1" }), "");
    assert_eq!(names(), before);
}

#[test]
fn the_lists_count_machines_and_calls() {
    let world = World::named("binders");
    let file = world.open(M30, "t300010");
    for _ in 0..2 {
        world.change(file, |esd| insert_call(esd, 1, 0, 0x7fff_fffe).unwrap()).unwrap();
    }
    let machines = world.call("esd/machines", json!({ "file": file }));
    let counts = |info: &Value| json!([info["label"], info["stateCount"], info["callCount"]]);
    let machines: Vec<_> = machines["machines"].as_array().unwrap().iter().map(counts).collect();
    assert_eq!(machines, [json!(["1", 5, 0]), json!(["x0", 1, 0]), json!(["x1", 2, 2])]);
    let files = world.call("esd/files", json!({ "container": world.container(M30) }));
    let files: Vec<_> = files["files"].as_array().unwrap().iter().map(|info| info["machineCount"].clone()).collect();
    assert_eq!(files, [json!(3), json!(3), Value::Null], "one can't be read");
}

#[test]
fn a_chosen_compression_is_used() {
    let world = World::named("binders");
    world.open(M30, "t300010");
    world.host.shared.update::<Settings, _>(|all| {
        all.param_editor.ParamEditor_CompressionOverride = ParamSaveCompressionType::DCX_DFLT_11000_44_9;
    });
    world.run("header m30_00_00_00.talkesdbnd t300010 5");
    world.save();
    let files = world.files();
    let compression = |side: &str| unpacked(&files[&format!("{side}/{TALK}")]).1;
    assert_eq!(compression("project"), DcxType::DcxDflt11000_44_9);
    assert_ne!(compression("project"), compression("game"));
}

#[test]
fn commands_and_events() {
    let world = World::named("binders");
    let events = Arc::new(Events::default());
    world.host.subscribe(events.clone());
    let changed = || {
        let events = std::mem::take(&mut *events.0.lock().unwrap());
        let docs = events.into_iter().filter_map(|event| match event {
            Event::DocChanged(changed) => Some(changed.docs),
            _ => None,
        });
        docs.flatten().collect::<Vec<_>>()
    };
    let doc = world.container(M30);
    world.call_task("esd/open", json!({ "container": doc }));
    assert_eq!(changed(), [doc]);
    world.call_task("esd/open", json!({ "container": doc }));
    assert_eq!(changed(), []);
    let file = world.file(M30, "t300010");
    let block = world.block(file, "1", "0");
    world.call_task("esd/comment/set", json!({ "block": block, "text": "hello" }));
    assert!(changed().contains(&doc));
    assert_eq!(world.comment(block).as_deref(), Some("hello"));
    // The part of `esd/comment/set` that doesn't write it
    world.edit(|project| change_comment(project, block, "later")).unwrap();
    let is_unsaved = |event: &Event| matches!(event, Event::FilesChanged(changed) if !changed.unsaved.is_empty());
    assert!(events.0.lock().unwrap().iter().any(is_unsaved));
    let navigate = |command: &[&str]| world.edit(|project| EsdEditor.navigate(project, command));
    for command in
        [&["select", "M30_00_00_00.talkesdbnd", "t300010", "1"][..], &["search", " 12"], &["search", "12", "0"]]
    {
        navigate(command).unwrap();
    }
    for command in [&["select", "m29"][..], &["search", "x"], &["select"], &[]] {
        navigate(command).unwrap_err();
    }

    let change = |change: &dyn Fn(&mut Project)| {
        let changed = world.edit(|project| {
            change(project);
            Ok(())
        });
        changed.unwrap();
    };
    change(&|project| EsdEditor.mark_unsaved(project));
    assert_eq!(world.unsaved(), [format!("/{TALK}")]);
    change(&|project| EsdEditor.unload(project));
    assert!(world.host.read_project(world.id, |project| Ok(EsdEditor.unsaved(project))).unwrap().is_empty());
    assert!(world.edit(|project| Ok(project.documents().of("esd").count())).unwrap() == 0);
}

#[test]
fn a_translated_name_has_its_original() {
    let world = World::named("names");
    let machines =
        world.call("esd/machines", json!({ "file": world.open("event_m10_02_00_00", "event_m10_02_00_00") }));
    let original = |id: &str| {
        let mut machines = machines["machines"].as_array().unwrap().iter();
        machines.find(|info| info["id"] == id).unwrap()["originalName"].as_str()
    };
    assert_eq!(original("1001"), Some("はじめ"), "from the game's file");
    assert_eq!(original("1010"), Some("テキスト石碑_02"), "from the alias");
    assert_eq!(original("1"), None);
    let other = world.open("other", "other");
    world.read(|project, bank| {
        let (file, aliases) = (bank.file(other).unwrap(), &project.parts.get::<ProjectModel>().unwrap().aliases);
        let originals = [1, 2].map(|machine| file.original_machine_name(aliases, machine));
        assert_eq!(originals, [None, None], "aliases that aren't translations");
    });
}
