//! `tests/fixtures/param_search_engine` is made by `parity-app/Generators/ParamSearchEngine.cs`: what the C# finds in a small
//! project, and its messages. The patterns are tested in `pattern.rs`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_param::bank::{load_other, ParamBanks, ParamDoc, ParamEditor};
use ed_param::search_engine::*;
use sb_contract::*;
use sb_params::{DetachedRow, Value};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::Settings;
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
        world.host.edit_project(id, |project| Ok(drop(project.parts.insert(Variables(variables.into()))))).unwrap();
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

fn name_of(doc: &ParamDoc, field: &SearchField) -> String {
    match field {
        SearchField::Id => "ID".into(),
        SearchField::Name => "Name".into(),
        SearchField::Column(column) => doc.param().field(column).unwrap().internal_name.clone(),
    }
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
            Ok(found.iter().map(|field| name_of(doc, field)).collect())
        }
        _ => panic!("{kind}"),
    }
}

/// A message of .NET itself, for which there is a better one here.
fn is_of_dotnet(message: &str) -> bool {
    let starts = ["Invalid pattern", "The input string", "Unable to cast", "Object reference not set", "The given key"];
    starts.iter().any(|start| message.contains(&format!("\": {start}")))
}

#[test]
fn finds_what_csharp_finds() {
    let fixture = fixture();
    let world = World::new(&fixture.files);
    let mut wrong = Vec::new();
    world.read(|project, banks| {
        for case in &fixture.cases {
            let ours = search(project, banks, case);
            let same = match (&ours, &case.error) {
                (Ok(found), None) => *found == case.found,
                (Err(error), Some(message)) => error.message == *message || is_of_dotnet(message),
                _ => false,
            };
            if !same {
                wrong.push(format!(
                    "{} {:?} lenient={} {:?}\n    ours {:?}\n    C#   {:?} {:?}",
                    case.kind,
                    case.param,
                    case.lenient,
                    case.text,
                    ours.map_err(|e| e.message),
                    case.found,
                    case.error
                ));
            }
        }
    });
    assert!(wrong.is_empty(), "{} of {}\n{}", wrong.len(), fixture.cases.len(), wrong.join("\n"));
}
