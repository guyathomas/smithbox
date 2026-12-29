//! Merge behavior graphs through the commands and lists used by the Behavior Editor.
mod common;

use common::page::Page;
use common::{binder, sample, Files};
use ed_havok::bank::{open_binder, Category, HavokEditor};
use ed_havok::behavior_core::{Behavior, Symbols};
use ed_havok::behavior_ops::VariableType;
use ed_havok::doc_model::{Draft, HavokDocs, IndexRole, Place};
use sb_containers::Bnd4;
use sb_contract::{assert_bindings, Editor, ErrorCode, HistoryId, Result, SaveReport, SaveScope, TaskContext};
use sb_edit::Edit;
use sb_havok::{profile, HavokDocument, Value as Hk};
use sb_io::SoulsFile;
use sb_project::vfs::{ProjectFiles, VfsPath};
use serde_json::{json, Value};

const FILE: &str = "chr/c2010.behbnd.dcx";
const NAME: &str = "chr/c2010/Behaviors/c9997.hkx";
const ROWS: &str = "behavior/merge/rows";
const HISTORY: HistoryId = HistoryId { editor: "behavior", view: 0 };

#[test]
fn bindings() {
    assert_bindings("ed-havok/merge", ed_havok::behavior_ops::merge::register);
}

fn doc(bytes: &[u8]) -> HavokDocument {
    HavokDocument::read(bytes, &profile::ER, None).unwrap()
}

fn edit(update: impl FnOnce(Behavior, &mut Draft)) -> Vec<u8> {
    let mut document = doc(&sample("er.hkx"));
    let symbols = Symbols::new(&document).unwrap();
    let mut draft = Draft::new(&document);
    update(Behavior::new(&document, &symbols), &mut draft);
    draft.finish().unwrap().apply_to(&mut document).unwrap();
    document.write().unwrap()
}

fn named(file: Behavior, name: &str) -> Place {
    file.symbols.objects().iter().find(|p| file.text(p, "name") == name).unwrap_or_else(|| panic!("{name}")).clone()
}

fn live<T>(page: &Page, read: impl FnOnce(Behavior) -> T) -> T {
    page.0
        .host
        .read_project(page.0.id, |project| {
            let docs = project.parts.get::<HavokDocs>()?;
            let doc = docs.iter().next().unwrap();
            let symbols = Symbols::of(doc).unwrap();
            Ok(read(Behavior::new(doc.document(), &symbols)))
        })
        .unwrap()
}

fn project(mine: &[u8], theirs: &[u8]) -> Page {
    let entries = |graph: &[u8]| binder(&[(NAME, graph)]);
    let files = Files::from([
        (format!("game/{FILE}"), entries(&sample("er.hkx"))),
        (format!("project/{FILE}"), entries(mine)),
        ("other.hkx".to_owned(), theirs.to_vec()),
    ]);
    Page::with(&files)
}

fn analyse(page: &Page) -> Result<Value> {
    let source = json!({"path":page.0.folder.join("other.hkx"),"entry":"other.hkx"});
    page.0.task("behavior/merge/analyse", json!({"view":0,"source":source,"base":null}))
}

fn rows(page: &Page, review: &Value, group: &str) -> Vec<Value> {
    page.0.rows(ROWS, json!({"review":review["id"],"group":group,"text":""}))
}

fn choose(page: &Page, review: &Value, scope: Value, choice: &str) -> Value {
    page.0.call("behavior/merge/choose", json!({"review":review["id"],"scope":scope,"choice":choice})).unwrap()
}

fn apply(page: &Page, review: &Value) -> Result<Value> {
    page.0.task("behavior/merge/apply", review["id"].clone())
}

fn take(page: &Page, review: &Value) -> Value {
    let result = apply(page, review).unwrap();
    assert_eq!(result["problems"], json!([]), "{result}");
    assert!(result["applied"].as_u64().unwrap() > 0, "{review}");
    result
}

fn graph(value: i32) -> Vec<u8> {
    edit(|f, d| d.set_field(&named(f, "Root_SM"), "syncVariableIndex", value).unwrap())
}

fn saved_value(bytes: &[u8]) -> i32 {
    let graph = doc(bytes);
    let symbols = Symbols::new(&graph).unwrap();
    let f = Behavior::new(&graph, &symbols);
    f.int(&named(f, "Root_SM"), "syncVariableIndex")
}

fn save(page: &Page) -> SaveReport {
    let cx = TaskContext::detached(&page.0.host, Some(page.0.id));
    HavokEditor::Behavior.save(&cx, SaveScope::All).unwrap()
}

fn live_and_reopened(page: &Page, check: impl Fn(Behavior)) {
    live(page, &check);
    let report = save(page);
    assert_eq!((report.saved.len(), report.failed.len()), (1, 0), "{report:?}");
    let data = std::fs::read(page.0.folder.join("project").join(FILE)).unwrap();
    let binder = Bnd4::from_bytes(&data).unwrap();
    let reopened = doc(&binder.files[0].bytes);
    let symbols = Symbols::new(&reopened).unwrap();
    check(Behavior::new(&reopened, &symbols));
}

fn refuses_changed_graph(page: &Page, bytes: &[u8]) {
    let path = page.0.folder.join("project").join(FILE);
    std::fs::write(&path, bytes).unwrap();
    // Opening the binder again refreshes its listing. The edited document still
    // belongs to the version that was open when the user reviewed the merge.
    let cx = TaskContext::detached(&page.0.host, Some(page.0.id));
    open_binder(&cx, None, Category::Behavior, &VfsPath::new(&format!("/{FILE}")).unwrap()).unwrap();
    assert_save_conflict(page, bytes);
}

fn assert_save_conflict(page: &Page, bytes: &[u8]) {
    let path = page.0.folder.join("project").join(FILE);
    let report = save(page);
    assert_eq!((report.saved.len(), report.failed.len()), (0, 1), "{report:?}");
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    page.0
        .host
        .read_project(page.0.id, |p| {
            assert_eq!(HavokEditor::Behavior.unsaved(p).len(), 1);
            Ok(())
        })
        .unwrap();
}

#[test]
fn file_and_field_choices_override_defaults_and_expire_with_the_saved_revision() {
    let changed = |value: i32| {
        edit(|file, d| {
            d.set_field(&named(file, "Root_SM"), "syncVariableIndex", value).unwrap();
            d.set_field(&named(file, "Event_SM"), "syncVariableIndex", value).unwrap();
        })
    };
    let page = project(&changed(2), &changed(3));
    let review = analyse(&page).unwrap();
    assert_eq!(review["unresolved"], 2, "{review}");
    assert!(apply(&page, &review).is_err());
    let conflicts = rows(&page, &review, "Conflict");
    let root = &conflicts.iter().find(|c| c["cells"][1].as_str().unwrap().contains("Root_SM")).unwrap()["id"];
    let next = choose(&page, &review, json!({"kind":"Strategy"}), "Theirs");
    assert!(apply(&page, &review).is_err());
    let next = choose(&page, &next, json!({"kind":"Owner","row":root}), "Ours");
    assert_eq!(next["chosen"], 1);
    let next = choose(&page, &next, json!({"kind":"Field","row":root}), "Theirs");
    assert_eq!(next["chosen"], 2);
    let next = choose(&page, &next, json!({"kind":"Field","row":root}), "Default");
    take(&page, &next);
    let values = || live(&page, |f| ["Root_SM", "Event_SM"].map(|name| f.int(&named(f, name), "syncVariableIndex")));
    assert_eq!(values(), [2, 3]);
    assert!(analyse(&page).is_err());
    page.undo();
    assert_eq!(values(), [2, 2]);
    assert!(apply(&page, &next).is_err());
    // Behavior documents use UnsavedRule::AnyEdit, including when undo restored the saved values.
    assert!(analyse(&page).is_err());
    assert_eq!(save(&page).saved.len(), 1);
    let next = analyse(&page).unwrap();
    page.0.host.edit_project(page.0.id, |p| p.redo(HISTORY).map(drop)).unwrap();
    assert_eq!(values(), [2, 3]);
    assert!(apply(&page, &next).is_err());
}

fn extra_state(name: &str, id: i32) -> Vec<u8> {
    edit(|f, d| {
        let root = named(f, "Root_SM");
        let list = root.field(f.document, "states").unwrap();
        let mut state = f.record(&f.states(&root).next().unwrap()).unwrap().clone();
        state.set("name", name).unwrap();
        state.set("stateId", id).unwrap();
        let new = d.add(state);
        d.push(&list, new).unwrap();
        d.set_field(&root, "startStateId", id).unwrap();
        let wildcard = f.wildcards(&root).next().unwrap();
        d.set_field(&wildcard, "toStateId", id).unwrap();
    })
}

#[test]
fn state_id_collisions_are_reserved_and_fields_use_the_new_number() {
    let page = project(&extra_state("Mine", 8), &extra_state("Other", 8));
    let event = live(&page, |file| {
        let transition = file.wildcards_to(&named(file, "Root_SM"), 8).next().unwrap();
        file.int(&transition, "eventId")
    });
    let plan = analyse(&page).unwrap();
    let plan = choose(&page, &plan, json!({"kind":"Strategy"}), "Theirs");
    let report = take(&page, &plan);
    assert!(report["notes"].to_string().contains("Renumbered"), "{report}");
    live_and_reopened(&page, |file| {
        let machine = named(file, "Root_SM");
        assert_eq!(file.state_name(&machine, 8), Some("Mine"));
        assert_eq!(file.state_name(&machine, 9), Some("Other"));
        assert_eq!(file.int(&machine, "startStateId"), 9);
        for target in [8, 9] {
            assert!(file.wildcards_to(&machine, target).any(|transition| file.int(&transition, "eventId") == event));
        }
    });
    page.undo();
    live(&page, |f| assert_eq!(f.state_name(&named(f, "Root_SM"), 9), None));
}

#[test]
fn state_references_distinguish_repeated_names_within_one_machine() {
    let graph = |start: Option<i32>| {
        edit(|f, d| {
            let root = named(f, "Root_SM");
            let list = root.field(f.document, "states").unwrap();
            for id in [100, 101] {
                let mut state = f.record(&f.states(&root).next().unwrap()).unwrap().clone();
                state.set("name", "Repeated").unwrap();
                state.set("stateId", id).unwrap();
                let new = d.add(state);
                d.push(&list, new).unwrap();
            }
            if let Some(id) = start {
                d.set_field(&root, "startStateId", id).unwrap();
            }
        })
    };
    let incoming = graph(Some(101));
    for start in [None, Some(100)] {
        let page = project(&graph(start), &incoming);
        let selected = || live(&page, |file| file.int(&named(file, "Root_SM"), "startStateId"));
        let before = selected();
        let review = analyse(&page).unwrap();
        let review = choose(&page, &review, json!({"kind":"Strategy"}), "Theirs");
        take(&page, &review);
        assert_eq!(selected(), 101);
        page.undo();
        assert_eq!(selected(), before);
    }
}

#[test]
fn changing_variable_storage_replaces_the_word_and_initial_value_together() {
    let incoming = edit(|f, d| {
        let i = f.find_variable("IsAttacking").unwrap();
        let words = f.variable_value(i).unwrap();
        let quads = Place::from(words.object).field(f.document, "quadVariableValues").unwrap();
        let slot = d.push(&quads, sb_io::Vector4 { x: 3.0, y: 4.0, z: 5.0, w: 6.0 }).unwrap();
        d.set_field(&words, "value", slot as i32).unwrap();
        d.set_field(&f.variable_info(i).unwrap(), "type", 7).unwrap();
    });
    let page = project(&sample("er.hkx"), &incoming);
    let review = analyse(&page).unwrap();
    assert_eq!(review["chosen"], 1, "{review}");
    take(&page, &review);
    live_and_reopened(&page, |f| {
        let i = f.find_variable("IsAttacking").unwrap();
        assert_eq!(f.variable_type(i), Some(VariableType::Vector4));
        let Some(Hk::Vector4(v)) = f.listed_value(i).unwrap().value(f.document) else { panic!("missing vector") };
        assert_eq!([v.x, v.y, v.z, v.w], [3., 4., 5., 6.]);
    });
    page.undo();
    live(&page, |f| assert_eq!(f.variable_type(0), Some(VariableType::Bool)));
}

#[test]
fn the_same_variable_index_can_name_different_variables_in_the_two_graphs() {
    let with_variable = |name: &str| {
        edit(|f, d| {
            let names = f.symbols.string_data.field(f.document, "variableNames").unwrap();
            d.set_item(&names, 3, name).unwrap();
            d.set_field(&named(f, "Root_SM"), "syncVariableIndex", 3).unwrap();
        })
    };
    let page = project(&with_variable("Mine"), &with_variable("Other"));
    let plan = analyse(&page).unwrap();
    let plan = choose(&page, &plan, json!({"kind":"Strategy"}), "Theirs");
    take(&page, &plan);
    live_and_reopened(&page, |file| {
        let variable = file.int(&named(file, "Root_SM"), "syncVariableIndex");
        assert_eq!(file.variable_name(3), Some("Mine"));
        assert_eq!(file.variable_name(variable), Some("Other"));
    });
    page.undo();
    live(&page, |file| {
        assert_eq!(file.int(&named(file, "Root_SM"), "syncVariableIndex"), 3);
        assert_eq!(file.find_variable("Other"), None);
    });
}

#[test]
fn new_names_arrive_before_object_references_and_removals_are_opt_in() {
    let incoming = edit(|f, d| {
        let names = &f.symbols.string_data;
        let list = names.field(f.document, "eventNames").unwrap();
        d.set_item(&list, 1, "MyNewEvent").unwrap();
        d.set_field(&named(f, "Root_SM"), "returnToPreviousStateEventId", 1).unwrap();
    });
    let page = project(&sample("er.hkx"), &incoming);
    let plan = analyse(&page).unwrap();
    assert_eq!(rows(&page, &plan, "Add").len(), 1, "{plan}");
    let removed = rows(&page, &plan, "Remove");
    assert!(removed.iter().any(|r| r["cells"][1] == "Event W_Idle" && r["cells"][6] == "Ours"), "{removed:?}");
    take(&page, &plan);
    live(&page, |f| {
        let event = f.int(&named(f, "Root_SM"), "returnToPreviousStateEventId");
        assert_eq!(f.names(IndexRole::Event).unwrap().get(event), Some("MyNewEvent"));
        assert!(f.find_event("W_Idle").is_some());
    });
}

#[test]
fn external_base_and_multiple_binder_entries_are_independent_of_the_game_copy() {
    let page = project(&sample("er.hkx"), &sample("er_mod.hkx"));
    let path = page.0.folder.join("source.behbnd.dcx");
    let binder = binder(&[(NAME, &sample("er.hkx")), ("chr/c2010/Behaviors/c9998.hkx", &sample("er_mod.hkx"))]);
    std::fs::write(&path, binder).unwrap();
    let entries: Vec<String> = page.0.task("behavior/merge/files", json!({"path":path})).unwrap();
    assert_eq!(entries.len(), 2);
    let input = json!({"path":path,"entry":entries.iter().find(|s|s.contains("c9998")).unwrap()});
    let plan: Value = page.0.task("behavior/merge/analyse", json!({"view":0,"source":input,"base":input})).unwrap();
    assert_eq!(plan["actions"], 0, "{plan}");
    let plan = analyse(&page).unwrap();
    assert!(plan["actions"].as_u64().unwrap() > 0);
    page.0.call::<()>("behavior/merge/forget", json!({"view":0})).unwrap();
    assert!(apply(&page, &plan).is_err());

    std::fs::write(page.0.folder.join("other.hkx"), graph(3)).unwrap();
    take(&page, &analyse(&page).unwrap());
    let outside = common::binder(&[(NAME, &graph(2))]);
    refuses_changed_graph(&page, &outside);
    let target = page.0.folder.join("project").join(FILE);
    let original = sample("er.hkx");
    std::fs::write(&target, common::binder(&[("notes", b"new"), (NAME, &original)])).unwrap();
    assert_eq!(save(&page).saved.len(), 1);
    let merged = std::fs::read(&target).unwrap();
    let written = Bnd4::from_bytes(&merged).unwrap();
    assert_eq!(written.files[0].bytes, b"new");
    assert_eq!(saved_value(&written.files[1].bytes), 3);
    page.undo();
    refuses_changed_graph(&page, &outside);
    std::fs::write(&target, merged).unwrap();
    assert_eq!(save(&page).saved.len(), 1);
    let undone = Bnd4::from_bytes(&std::fs::read(target).unwrap()).unwrap();
    assert_eq!(undone.files[0].bytes, b"new");
    assert_eq!(saved_value(&undone.files[1].bytes), saved_value(&original));
}

#[test]
fn a_new_occurrence_cannot_redirect_a_merge_even_when_the_first_graph_is_identical() {
    let original = sample("er.hkx");
    let page = project(&original, &graph(3));
    take(&page, &analyse(&page).unwrap());
    for first in [&graph(2), &original] {
        refuses_changed_graph(&page, &binder(&[(NAME, first), (NAME, &original)]));
    }
}

fn redirect(page: &Page) -> std::path::PathBuf {
    let folder = page.0.folder.join("recovered");
    page.0.host.read_project(page.0.id, |p| p.parts.get::<ProjectFiles>()?.redirect_writes(&folder)).unwrap();
    folder.join(FILE)
}

#[test]
fn recovery_can_keep_an_edit_to_a_changed_graph_only_in_the_separate_copy() {
    let original = sample("er.hkx");
    let page = project(&original, &graph(3));
    take(&page, &analyse(&page).unwrap());
    let changed = graph(2);
    let live = page.0.folder.join("project").join(FILE);
    // Refreshing the list with a replacement ID must not retarget the open document.
    let replaced = binder(&[("notes", b"new"), (NAME, &changed)]);
    refuses_changed_graph(&page, &replaced);
    let copy = redirect(&page);
    assert_save_conflict(&page, &replaced);
    assert!(!copy.exists());
    for bytes in [binder(&[(NAME, &changed), (NAME, &original)]), binder(&[("notes", b"new")])] {
        std::fs::write(&live, &bytes).unwrap();
        assert_save_conflict(&page, &bytes);
        assert!(!copy.exists());
    }

    let outside = binder(&[(NAME, &changed), ("notes", b"new")]);
    std::fs::write(&live, &outside).unwrap();
    let report = save(&page);
    assert_eq!((report.saved.len(), report.failed.len()), (1, 0), "{report:?}");
    assert_eq!(std::fs::read(live).unwrap(), outside);
    let recovered = Bnd4::from_bytes(&std::fs::read(copy).unwrap()).unwrap();
    assert_eq!(recovered.files.len(), 2);
    assert_eq!(saved_value(&recovered.files[0].bytes), 3);
    assert_eq!(recovered.files[1].bytes, b"new");
}

#[test]
fn recovery_skips_forced_saves_of_a_clean_selected_behavior() {
    let page = project(&sample("er.hkx"), &graph(3));
    page.0.host.shared.update::<sb_settings::Settings, _>(|settings| {
        settings.behavior_editor.BehaviorEditor_Allow_Unmodified_Save = true;
    });
    let live = page.0.folder.join("project").join(FILE);
    let outside = binder(&[(NAME, &graph(2))]);
    std::fs::write(&live, &outside).unwrap();
    let cx = TaskContext::detached(&page.0.host, Some(page.0.id));
    let current = || HavokEditor::Behavior.save(&cx, SaveScope::Current { view: HISTORY.view }).unwrap();
    assert_eq!(current().failed[0].error.code, ErrorCode::Conflict);
    let copy = redirect(&page);
    let report = current();
    assert!(report.saved.is_empty() && report.failed.is_empty(), "{report:?}");
    assert!(!copy.exists());
    assert_eq!(std::fs::read(live).unwrap(), outside);
}

#[test]
fn recovery_cannot_guess_which_duplicate_graph_changed() {
    let original = sample("er.hkx");
    let other = graph(2);
    let files = Files::from([
        (format!("game/{FILE}"), binder(&[(NAME, &original)])),
        (format!("project/{FILE}"), binder(&[(NAME, &original), (NAME, &other)])),
        ("other.hkx".to_owned(), graph(3)),
    ]);
    let page = Page::with(&files);
    take(&page, &analyse(&page).unwrap());
    let swapped = binder(&[(NAME, &other), (NAME, &original)]);
    refuses_changed_graph(&page, &swapped);
    let copy = redirect(&page);
    assert_save_conflict(&page, &swapped);
    assert!(!copy.exists());
}

#[test]
fn publishing_a_graph_cannot_overwrite_an_unrelated_late_addition() {
    let original = sample("er.hkx");
    let page = project(&original, &graph(3));
    take(&page, &analyse(&page).unwrap());
    let outside = binder(&[(NAME, &original), ("notes", b"late")]);
    let target = page.0.folder.join("project").join(FILE);
    page.0
        .host
        .read_project(page.0.id, |p| {
            let (path, incoming) = (target.clone(), outside.clone());
            p.parts.get::<ProjectFiles>()?.before_write(move |_| {
                std::fs::write(&path, &incoming).unwrap();
                Ok(())
            });
            Ok(())
        })
        .unwrap();
    assert_save_conflict(&page, &outside);
    page.0
        .host
        .read_project(page.0.id, |p| {
            p.parts.get::<ProjectFiles>()?.before_write(|_| Ok(()));
            Ok(())
        })
        .unwrap();
    assert_eq!(save(&page).saved.len(), 1);
    let written = Bnd4::from_bytes(&std::fs::read(target).unwrap()).unwrap();
    assert_eq!(saved_value(&written.files[0].bytes), 3);
    assert_eq!(written.files[1].bytes, b"late");
}

#[test]
fn an_existing_duplicate_stays_intact_when_the_first_graph_is_merged() {
    let original = sample("er.hkx");
    let other = graph(2);
    let files = Files::from([
        (format!("game/{FILE}"), binder(&[(NAME, &original)])),
        (format!("project/{FILE}"), binder(&[(NAME, &original), (NAME, &other)])),
        ("other.hkx".to_owned(), graph(3)),
    ]);
    let page = Page::with(&files);
    take(&page, &analyse(&page).unwrap());
    let target = page.0.folder.join("project").join(FILE);
    for value in [3, saved_value(&original)] {
        assert_eq!(save(&page).saved.len(), 1);
        let written = Bnd4::from_bytes(&std::fs::read(&target).unwrap()).unwrap();
        assert_eq!(written.files.len(), 2);
        assert_eq!(saved_value(&written.files[0].bytes), value);
        assert_eq!(written.files[1].bytes, other);
        if value == 3 {
            page.undo();
        }
    }
}

#[test]
fn removal_and_order_of_named_states_are_separate_choices() {
    let incoming = edit(|f, d| {
        let states = named(f, "Root_SM").field(f.document, "states").unwrap();
        assert!(states.items(f.document).unwrap().len() >= 3);
        let first = states.item(0).value(f.document).unwrap();
        let second = states.item(1).value(f.document).unwrap();
        d.set_item(&states, 0, second).unwrap();
        d.set_item(&states, 1, first).unwrap();
        d.remove(&states, 2).unwrap();
    });
    let page = project(&sample("er.hkx"), &incoming);
    let order = || live(&page, |f| f.state_names(&named(f, "Root_SM")).map(|(id, _)| id).collect::<Vec<_>>());
    let original = order();
    let plan = analyse(&page).unwrap();
    assert!(!rows(&page, &plan, "Reorder").is_empty(), "{plan}");
    let removed = rows(&page, &plan, "Remove");
    assert!(
        removed.iter().any(|row| row["cells"][2].as_str().is_some_and(|s| s.starts_with("states["))),
        "{removed:?}"
    );
    let plan = choose(&page, &plan, json!({"kind":"All","group":"Remove"}), "Ours");
    take(&page, &plan);
    let mut expected = original.clone();
    expected.swap(0, 1);
    assert_eq!(order(), expected);
    page.undo();
    assert_eq!(order(), original);
}

#[test]
fn changed_state_removed_on_our_side_may_be_restored_without_renaming() {
    let mine = edit(|f, d| {
        let states = named(f, "Root_SM").field(f.document, "states").unwrap();
        d.remove(&states, 1).unwrap();
    });
    let incoming = edit(|f, d| {
        let state = f.states(&named(f, "Root_SM")).nth(1).unwrap();
        d.set_field(&state, "probability", 0.321f32).unwrap();
    });
    let page = project(&mine, &incoming);
    let initial = analyse(&page).unwrap();
    let changes = rows(&page, &initial, "Restore");
    assert!(!changes.is_empty(), "{initial}");
    let restored = choose(&page, &initial, json!({"kind":"All","group":"Restore"}), "Theirs");
    take(&page, &restored);
    live(&page, |f| {
        let state = f.states(&named(f, "Root_SM")).nth(1).unwrap();
        assert!(
            matches!(state.field(f.document,"probability").unwrap().value(f.document),Some(Hk::Float(v)) if v == 0.321)
        );
        f.document.write().unwrap();
    });
    page.undo();
}
