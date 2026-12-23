//! `tests/fixtures/param_search_engine` is made by `parity-app/Generators/ParamSearchEngine.cs`: what the C# finds in a small
//! project, and its messages. The patterns are tested in `pattern.rs`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_param::bank::{load_other, ParamBanks, ParamDoc, ParamEditor};
use ed_param::edit_core::{Clipboard, ParamField, ParamViews};
use ed_param::search_engine::*;
use sb_contract::list::SelectMode;
use sb_contract::*;
use sb_params::{DetachedRow, Value};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::{Localization, Settings};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    files: BTreeMap<String, String>,
    cases: Vec<Case>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    kind: String,
    param: Option<String>,
    lenient: bool,
    text: String,
    found: Vec<String>,
    error: Option<String>,
}

fn fixture() -> Fixture {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/param_search_engine/searches.json");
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

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    fn new(files: &BTreeMap<String, String>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("param-search-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), from_base64(data)).unwrap();
        }
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        ed_param::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let model = |name: &str| {
            let descriptor = Descriptor {
                project_type: ProjectType::ER,
                project_path: folder.join(name).display().to_string(),
                data_path: folder.join("game").display().to_string(),
                enable_param_editor: true,
                ..Descriptor::default()
            };
            ProjectModel::open(&descriptor, &host.shared.get::<Settings>(), &english(), |_| Ok(())).unwrap().0
        };
        let project = model("project");
        let fill = |to: &mut Project| {
            to.parts.insert(project.files.clone());
            to.parts.insert(project);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        let world = Self { host: host.clone(), id, folder: folder.clone() };
        ParamEditor.load(&world.cx()).unwrap();
        load_other(&world.cx(), "other", &model("other").files).unwrap();
        let variables = [("x", Value::I32(100)), ("name", Value::Text("Sword".into())), ("half", Value::F64(0.5))];
        let variables = variables.map(|(name, value)| (name.to_owned(), value));
        let set = |project: &mut Project| {
            project.parts.insert(Variables(variables.into()));
            Ok(())
        };
        world.host.edit_project(id, set).unwrap();
        world
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    fn read<R>(&self, read: impl FnOnce(&Project, &ParamBanks) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<ParamBanks>()?))).unwrap()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn context<'a>(project: &'a Project, selected: &[u32]) -> SearchContext<'a> {
    let mut cx = SearchContext::new(project, 0).unwrap();
    cx.selected = selected.to_vec();
    cx
}

/// What a case finds here, written as in the fixture.
fn search(project: &Project, banks: &ParamBanks, case: &Case) -> Result<Vec<String>> {
    let accessories = banks.primary.get("EquipParamAccessory").unwrap();
    let selected = [accessories.row_uid(3), accessories.row_uid(1)];
    let cx = context(project, &selected);
    let (kind, of) = case.kind.split_once(' ').unwrap_or((&case.kind, ""));
    match kind {
        "params" => {
            let name = |id: &DocId| {
                let bank = if banks.primary.docs().any(|doc| doc.id == *id) { "project" } else { "other" };
                format!("{bank}/{}", banks.doc(*id).unwrap().name)
            };
            Ok(ParamSearch::parse(&case.text, case.lenient).run_in(&cx)?.iter().map(name).collect())
        }
        "vars" => VarSearch::parse(&case.text, case.lenient).run(&cx),
        "given" => {
            let copied_from = banks.primary.get("EquipMtrlSetParam").unwrap();
            let copies: Vec<DetachedRow> = (0..3).map(|index| copied_from.param().copy_row(index).unwrap()).collect();
            let rows = [3, 1].map(|index| RowRef::new(accessories, index).unwrap()).to_vec();
            let selection = GivenRows { doc: accessories, rows };
            let rows = copies.iter().map(|copy| RowRef::copied(copied_from, copy)).collect();
            let clipboard = GivenRows { doc: copied_from, rows };
            let found = GivenRowSearch::parse(&case.text, case.lenient).run(&cx, Some(selection), Some(clipboard))?;
            let source = |doc: &ParamDoc| if doc.id == accessories.id { "Selection" } else { "Clipboard" };
            Ok(found.iter().flat_map(|of| of.rows.iter().map(|row| format!("{}/{}", source(of.doc), row.id))).collect())
        }
        "rows" => {
            let bank = if of == "of project" { &banks.primary } else { &banks.others[0] };
            let doc = bank.get(case.param.as_ref().unwrap()).unwrap();
            let found = RowSearch::parse(&case.text, case.lenient).run_on(&cx, doc, RowRef::all(doc))?;
            Ok(found.iter().map(|row| row.index.unwrap().to_string()).collect())
        }
        "fields" => {
            let doc = banks.primary.get(case.param.as_ref().unwrap()).unwrap();
            let index = of.strip_prefix("of ").unwrap().parse().unwrap();
            let search = FieldSearch::parse(&case.text, case.lenient);
            let found = search.prepare(&cx, doc)?.run(RowRef::new(doc, index).unwrap())?;
            Ok(found.iter().map(|field| field.name(doc.param()).to_owned()).collect())
        }
        _ => panic!("{kind}"),
    }
}

/// A message of .NET itself, for which there is a better one here.
fn is_of_dotnet(message: &str) -> bool {
    let starts = ["Invalid pattern", "The input string", "Unable to cast", "Object reference not set", "The given key"];
    starts.iter().any(|start| message.contains(&format!("\": {start}")))
}

/// What is found instead where this differs from the C# on purpose. The top of `search_engine/mod.rs` has the reasons.
fn instead(case: &Case, cases: &[Case]) -> Option<Result<Vec<String>, String>> {
    let of_csharp = |text: &str, lenient: bool| {
        let same = |c: &&Case| {
            (&*c.kind, &c.param, &*c.text, c.lenient) == (&*case.kind, &case.param, text, lenient) && c.error.is_none()
        };
        cases.iter().find(same).unwrap_or_else(|| panic!("no case for {text}")).found.clone()
    };
    let is_accessory = case.param.as_deref() == Some("EquipParamAccessory");
    let is_rows = case.kind.starts_with("rows") && is_accessory;
    let in_project = case.kind == "rows of project";
    // Some rows of the project and of the other
    let rows = |project: &str, other: &str| {
        let rows = if in_project { project } else { other };
        Some(Ok(rows.split(' ').filter(|row| !row.is_empty()).map(str::to_owned).collect()))
    };
    let failed = |message: &str| Some(Err(format!("\"{}\": {message}", case.text)));
    match (&*case.text, case.lenient) {
        ("!Equip.*", _) => {
            let mut all = case.found.clone();
            all.retain(|name| !name.starts_with("project/Equip"));
            Some(Ok(all))
        }
        ("vars $half", _) => Some(Ok(vec!["half".into()])),
        (r"id \D", true) if is_rows => rows("6", "6"),
        ("propwhere weight modified", _) if is_rows => rows("2 4", "2 4 5"),
        ("propwhere weight !modified", _) if is_rows => rows("0 1 3 5 6", "0 1 3 6"),
        ("propwhere weight field_value 0.1", _) if is_rows => rows("1", "1"),
        ("vanillaprop weight 1", false) if is_rows => rows("0 2", "0 2"),
        ("auxprop other weight 1", false) if is_rows => rows("0", "0"),
        ("unique disableParamReserve2", _) if is_rows => rows("5", "4"),
        ("propwhere nothing weight", _) if is_rows => {
            failed(r#"there is no field named "nothing" (use \s for spaces)"#)
        }
        ("modifiedfilter", _) if is_rows => failed("the Modified Filter can't be used here"),
        ("!sword", true) if is_rows => {
            let found = of_csharp("sword", true);
            Some(Ok(case.found.iter().filter(|row| !found.contains(row)).cloned().collect()))
        }
        ("!", true) if is_rows => rows("", ""),
        ("!weight", _) if case.kind.starts_with("fields") && is_accessory => {
            Some(Ok(case.found.iter().filter(|field| *field != "weight").cloned().collect()))
        }
        ("default_value" | "!default_value" | "default_value && !field_value 0", false)
            if case.param.as_deref() == Some("ActionButtonParam") =>
        {
            Some(Ok(of_csharp(&case.text, true)))
        }
        _ => None,
    }
}

#[test]
fn finds_what_csharp_finds() {
    let fixture = fixture();
    let world = World::new(&fixture.files);
    let mut wrong = Vec::new();
    let mut changed = 0;
    world.read(|project, banks| {
        for case in &fixture.cases {
            let ours = search(project, banks, case).map_err(|error| error.message);
            let same = match (instead(case, &fixture.cases), &ours, &case.error) {
                (Some(expected), ours, _) => {
                    changed += 1;
                    expected == *ours
                }
                (None, Ok(found), None) => *found == case.found,
                (None, Err(error), Some(message)) => error == message || is_of_dotnet(message),
                _ => false,
            };
            if !same {
                wrong.push(format!("{case:?}\n    ours {ours:?}"));
            }
        }
    });
    assert!(wrong.is_empty(), "{} of {}\n{}", wrong.len(), fixture.cases.len(), wrong.join("\n"));
    assert_eq!((fixture.cases.len(), changed), (954, 50));
}

#[test]
fn searches_a_view_of_the_project() {
    let world = World::new(&fixture().files);
    let (doc, other, uids) = world.read(|_, banks| {
        let doc = banks.primary.get("EquipParamAccessory").unwrap();
        let other = banks.primary.get("ActionButtonParam").unwrap();
        (doc.id, other.id, (0..doc.rows().len()).map(|index| doc.row_uid(index)).collect::<Vec<_>>())
    });
    let gone = |result: Result<()>| assert_eq!(result.unwrap_err().code, ErrorCode::NotFound);
    world.read(|project, _| {
        let selected = RowSearch::parse("selected", true);
        assert!(selected.run(project, 0, doc).unwrap().is_empty());
        assert!(GivenRows::selected(project, 0).unwrap().is_none());
        assert!(GivenRows::copied(project).is_none());
        gone(selected.run(project, 9, doc).map(drop));
        gone(selected.run(project, 0, DocId(u32::MAX)).map(drop));
        gone(FieldSearch::parse("", true).run(project, 0, u32::MAX).map(drop));
        gone(GivenRows::selected(project, 9).map(drop));
    });
    let select = |project: &mut Project| {
        ParamViews::update(project, 0, |view| {
            view.select_param(doc);
            view.select(&[uids[3], uids[1]], SelectMode::Replace, None);
        })?;
        Clipboard::copy(project, other, &[]).map(drop)
    };
    world.host.edit_project(world.id, select).unwrap();
    world.read(|project, _| {
        // In the order of the param, not of the selection
        assert_eq!(RowSearch::parse("selected", true).run(project, 0, doc).unwrap(), [uids[1], uids[3]]);
        assert!(RowSearch::parse("selected", true).run(project, 0, other).unwrap().is_empty());
        assert_eq!(ParamSearch::parse("param EquipParamAccessory", false).run(project, 0).unwrap(), [doc]);
        let weight = FieldSearch::parse("weight", false).run(project, 0, uids[0]).unwrap();
        assert!(matches!(weight[..], [ParamField::Column(_)]));
        let given = GivenRows::selected(project, 0).unwrap().unwrap();
        let cx = SearchContext::new(project, 0).unwrap();
        let found =
            GivenRowSearch::parse("selection", false).run(&cx, Some(given), GivenRows::copied(project)).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].rows.iter().map(|row| row.uid().unwrap()).collect::<Vec<_>>(), [uids[3], uids[1]]);
    });
}

#[test]
fn says_why_it_cannot_search() {
    let world = World::new(&fixture().files);
    world.read(|project, banks| {
        let doc = banks.primary.get("EquipParamAccessory").unwrap().id;
        let error = |text: &str| RowSearch::parse(text, true).run(project, 0, doc).unwrap_err();
        let cx = SearchContext::new(project, 0).unwrap();
        let param = banks.primary.get("EquipParamAccessory").unwrap();
        for text in ["modifiedfilter", "!modifiedfilter", "all && semijoin refId EquipParamAccessory ID modifiedfilter"]
        {
            let found = RowSearch::parse(text, true).run_on(&cx, param, RowRef::all(param));
            assert_eq!(found.map(|rows| rows.len()).unwrap_err().code, ErrorCode::Unsupported, "{text}");
        }
        // In a list it works, but there are no rules here
        assert!(RowSearch::parse("modifiedfilter", true).run(project, 0, doc).unwrap().is_empty());
        let nested = "semijoin ID EquipParamAccessory ID ";
        assert!(RowSearch::parse(&(nested.repeat(20) + "all"), true).run(project, 0, doc).is_ok());
        assert!(error(&(nested.repeat(5000) + "all")).message.contains("too many searches"));
        assert!(error(r"name (a+)+(?<!x)b\").message.contains("ends with a \\"));
    });
}

#[test]
fn describes_every_filter() {
    let world = World::new(&fixture().files);
    let texts = world.host.shared.get::<Localization>();
    let has_text = |key: &str| assert_ne!(texts.get(key), key);
    let help = help();
    for command in &help {
        has_text(command.text);
        command.args.iter().for_each(|arg| has_text(arg));
    }
    let of = |kind| help.iter().filter(|command| command.kind == kind).map(|command| command.name).collect::<Vec<_>>();
    assert_eq!(of(SearchKind::GivenRows), ["selection", "clipboard"]);
    assert_eq!(of(SearchKind::Rows).len(), 26);
    assert!(GivenRowSearch::handles("!selection && id 1") && !GivenRowSearch::handles("param X"));
    assert!(VarSearch::handles("vars x") && !VarSearch::handles("selection"));
}

/// What someone is in the middle of typing is searched for as well.
#[test]
fn takes_any_text() {
    let parts = [
        "id",
        "name",
        "prop",
        "propref",
        "propwhere",
        "modified",
        "added",
        "mergeable",
        "conflicts",
        "fmg",
        "vanillaprop",
        "auxprop",
        "auxmodified",
        "semijoin",
        "semijoinrange",
        "param",
        "field",
        "unique",
        "idrange",
        "proprange",
        "selection",
        "clipboard",
        "vars",
        "original",
        "sub",
        "other",
        " ",
        " ",
        " ",
        " ",
        ":",
        ":",
        ";",
        "&&",
        "!",
        "$",
        "$x",
        "$half",
        "{",
        "}",
        "(",
        ")",
        "[",
        "]",
        "[^",
        "-",
        "\\",
        "*",
        "+",
        "?",
        "{2,",
        "|",
        "^",
        ".",
        ",",
        "0",
        "1",
        "-1",
        "99999999999999999999",
        "NaN",
        "é",
        "😀",
        "İ",
        "\t",
        "(?",
        "<",
        ">",
        "\\p{L}",
        "\\u",
        "sellValue",
        "EquipParamAccessory",
    ];
    let help = help();
    let parts: Vec<_> = parts.into_iter().chain(help.iter().map(|command| command.name)).collect();
    let world = World::new(&fixture().files);
    let mut dice = 0x5EED_u32;
    let mut below = |count: usize| {
        dice ^= dice << 13;
        dice ^= dice >> 17;
        dice ^= dice << 5;
        dice as usize % count
    };
    let rounds = std::env::var("ROUNDS").map_or(1000, |rounds| rounds.parse().unwrap());
    world.read(|project, banks| {
        let doc = banks.primary.get("EquipParamAccessory").unwrap();
        let cx = context(project, &[doc.row_uid(0)]);
        for _ in 0..rounds {
            let text: String = (0..1 + below(8)).map(|_| parts[below(parts.len())]).collect();
            for lenient in [true, false] {
                let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let _ = ParamSearch::parse(&text, lenient).run_in(&cx);
                    let _ = RowSearch::parse(&text, lenient).run(project, 0, doc.id);
                    let _ = FieldSearch::parse(&text, lenient).run(project, 0, doc.row_uid(0));
                    let _ = VarSearch::parse(&text, lenient).run(&cx);
                }));
                assert!(caught.is_ok(), "{text:?}");
            }
        }
    });
}
