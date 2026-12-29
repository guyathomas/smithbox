//! The FX merge as the editor and the whole-mod service use it.
#[path = "core/world.rs"]
#[allow(dead_code, reason = "the bank's tests use the rest")]
mod world;

use ed_fx::core::ResourceKind;
use ed_fx::merge::{free_id_for, FxMerger};
use sb_containers::{BinderFile, Bnd4};
use sb_contract::services::full_mod_merger::{FullModMerger, MergeInput, ModFile};
use sb_contract::{Call, ErrorCode, ProjectType, Result};
use sb_fx::fxr3::{Fxr, FxrAction, FxrGame, FxrNode};
use sb_io::SoulsFile;
use sb_settings::Settings;
use serde_json::{json, Value};
use world::{bnd4, sample, Files, World};

const A: &str = "/sfx/sfxbnd_commoneffects.ffxbnd.dcx";
const DES_A: &str = "/sfx/ds_sfxbnd_commoneffects.ffxbnd.dcx";
const DES_B: &str = "/sfx/ds_sfxbnd_m01.ffxbnd.dcx";
const B: &str = "/sfx/sfxbnd_c2040.ffxbnd.dcx";

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-fx/merge", ed_fx::merge::register);
}

fn fx(id: i32, target: i32) -> Vec<u8> {
    let mut fxr = Fxr::new(FxrGame::Er, id);
    if target != 0 {
        fxr.sfx_references.push(target);
        let action = FxrAction { r#type: 132, fields1: vec![target as u32], unk03: 0, ..Default::default() };
        fxr.root.children.push(FxrNode { r#type: 2001, actions: vec![action.clone(), action], ..Default::default() });
    }
    fxr.to_bytes().unwrap()
}

fn binder(effects: &[(i32, i32)], extra: &[(&str, &[u8])]) -> Vec<u8> {
    let mut items: Vec<_> =
        effects.iter().map(|&(id, target)| (format!("sfx/effect/f{id:09}.fxr"), fx(id, target))).collect();
    items.extend(extra.iter().map(|(name, bytes)| (name.to_string(), bytes.to_vec())));
    let files =
        items.iter().zip(1..).map(|((name, bytes), id)| (id, name.as_str(), bytes.as_slice())).collect::<Vec<_>>();
    bnd4(&files)
}

fn world(copies: &[(&str, &str, Vec<u8>)]) -> World {
    let files: Files = copies.iter().map(|(folder, path, data)| (format!("{folder}{path}"), data.clone())).collect();
    World::new(ProjectType::ER, &files)
}
fn call(w: &World, name: &str, args: Value) -> Result<Value> {
    let call = Call { name: name.to_owned(), project: Some(w.id), args };
    Ok(serde_json::from_str(&w.host.call(call)?.into_json()?).unwrap())
}
fn task(w: &World, name: &str, args: Value) -> Result<Value> {
    let id = serde_json::from_value(call(w, name, args)?).unwrap();
    Ok(serde_json::from_str(&w.host.shared.tasks().wait(id)?.into_json()?).unwrap())
}
fn analyse(w: &World, source: &str, removals: bool) -> Value {
    let from = if source.is_empty() {
        json!({"kind":"Folder","path":w.folder.join("mod")})
    } else {
        json!({"kind":"File","path":w.folder.join(source)})
    };
    task(w, "fx/merge/analyse", json!({"view":0,"from":from,"conflicts":"AskEach","removals":removals})).unwrap();
    call(w, "fx/merge/state", json!({"view":0})).unwrap()
}
fn apply(w: &World, plan: &Value) -> Result<Value> {
    task(w, "fx/merge/apply", json!({"view":0,"run":plan["run"]}))
}
fn group(plan: &Value, name: &str) -> Value {
    plan["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["label"].as_str().unwrap().starts_with(name))
        .unwrap_or_else(|| panic!("Missing {name} in {plan}"))["id"]
        .clone()
}
fn row(w: &World, plan: &Value, name: &str) -> Value {
    let args = json!({"view":0,"run":plan["run"],"group":group(plan,name),"filter":"All"});
    let list = call(w, "list/open", json!({"source":"fx/merge","args":args})).unwrap()["list"].clone();
    let results = call(w, "list/window", json!({"list":list,"first":0,"count":1})).unwrap();
    call(w, "list/close", json!({"list":list})).unwrap();
    results["rows"][0].clone()
}
fn current(w: &World, id: i32) -> Fxr {
    let doc = w.main(id);
    let bytes = w.read(|bank| bank.source(doc).unwrap().to_bytes().unwrap());
    Fxr::from_bytes(&bytes).unwrap()
}

#[test]
fn new_id_keeps_my_effect_and_retargets_incoming_proxies_only() {
    let w = world(&[
        ("game", A, binder(&[(10, 0)], &[])),
        ("project", A, binder(&[(10, 20), (20, 5)], &[])),
        ("mod", A, binder(&[(10, 0), (20, 8), (30, 20)], &[])),
    ]);
    let plan = analyse(&w, "", true);
    assert_eq!(plan["unresolved"], 1, "{plan}");
    assert!(apply(&w, &plan).is_err());
    let item = row(&w, &plan, "f20")["id"].clone();
    let assign = |id: &str| call(&w, "fx/merge/new-id", json!({"view":0,"run":plan["run"],"item":item,"value":id}));
    assert!(assign("30").is_err());
    assert!(assign("10").is_err());
    assign("21").unwrap();
    apply(&w, &plan).unwrap();
    assert_eq!(current(&w, 10).sfx_references, [20]);
    assert_eq!(current(&w, 20).sfx_references, [5]);
    assert_eq!(current(&w, 21).sfx_references, [8]);
    let linked = current(&w, 30);
    assert_eq!(linked.sfx_references, [21]);
    assert_eq!(linked.root.children[0].actions.iter().map(|a| a.fields1[0]).collect::<Vec<_>>(), [21, 21]);
    w.undo();
    w.read(|bank| assert!(bank.get(21).is_none() && bank.get(30).is_none()));
}

#[test]
fn stale_renumbering_cannot_redirect_an_incoming_proxy_to_the_local_effect() {
    let w = world(&[
        ("game", A, binder(&[(10, 0)], &[])),
        ("project", A, binder(&[(10, 20), (20, 5)], &[])),
        ("mod", A, binder(&[(10, 0), (20, 8), (30, 20)], &[])),
    ]);
    let plan = analyse(&w, "", true);
    let item = row(&w, &plan, "f20")["id"].clone();
    call(&w, "fx/merge/new-id", json!({"view":0,"run":plan["run"],"item":item,"value":"21"})).unwrap();
    // Effect 30 calls the incoming 20. If the proposed copy can no longer be made,
    // copying 30 unchanged would silently call the user's unrelated local effect.
    w.put(w.main(20), &fx(20, 17));
    let applied = apply(&w, &plan);
    assert_eq!(current(&w, 20).sfx_references, [17]);
    assert!(w.read(|bank| bank.get(21).is_none()));
    assert!(w.read(|bank| bank.get(30).is_none()));
    assert!(applied.is_err());
    w.undo();
    assert_eq!(current(&w, 20).sfx_references, [5]);
}

#[test]
fn stale_changes_are_left_out_while_independent_edits_and_resource_lists_apply() {
    let list = "sfx/list/f000000001.ffxreslist";
    let w = world(&[
        ("game", A, binder(&[(1, 3), (2, 4)], &[(list, b"old")])),
        ("mod", A, binder(&[(1, 5), (2, 6)], &[(list, b"new")])),
    ]);
    let plan = analyse(&w, "", false);
    assert_eq!(plan["unresolved"], 0, "{plan}");
    let doc = w.main(2);
    w.put(doc, &fx(2, 17));
    apply(&w, &plan).unwrap();
    assert_eq!(current(&w, 1).sfx_references, [5]);
    assert_eq!(current(&w, 2).sfx_references, [17]);
    w.read(|bank| assert_eq!(bank.get(1).unwrap().resource_list().content.as_deref(), Some(b"new".as_slice())));
    w.undo();
    assert_eq!(current(&w, 1).sfx_references, [3]);
    assert_eq!(current(&w, 2).sfx_references, [17]);
    w.undo();
    assert_eq!(current(&w, 2).sfx_references, [4]);
}

#[test]
fn replacing_a_list_rechecks_its_bytes_and_undo_removes_only_the_new_list() {
    let list = "sfx/list/f000000001.ffxreslist";
    let base = binder(&[(1, 3)], &[(list, b"old")]);
    let w = world(&[
        ("game", A, base.clone()),
        ("project", A, base.clone()),
        ("mod", A, binder(&[(1, 5), (2, 6)], &[(list, b"new")])),
    ]);
    let target = format!("project{A}");
    apply(&w, &analyse(&w, "", false)).unwrap();
    for other in [
        binder(&[(1, 3)], &[]),
        binder(&[(1, 3)], &[(list, b"changed")]),
        binder(&[(1, 3)], &[(list, b"old"), ("other/F000000001.ffxreslist", b"old")]),
    ] {
        w.write(&target, &other);
        let report = w.save();
        assert!(report.saved.is_empty());
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(w.file(&target), other);
        assert!(w.is_unsaved(w.main(1)));
    }
    w.write(&target, &base);
    assert_eq!(w.save_all(), [A]);
    assert_eq!(w.bytes_in(&target, "f000000001.ffxreslist"), b"new");
    assert!(w.names_in(&target).iter().any(|name| name == "f000000002.ffxreslist"));
    w.undo();
    assert_eq!(w.save_all(), [A]);
    assert_eq!(w.bytes_in(&target, "f000000001.ffxreslist"), b"old");
    assert_eq!(w.names_in(&target), ["f000000001.fxr", "f000000001.ffxreslist"]);
}

#[test]
fn undo_after_saving_the_last_effects_deletion_restores_its_actual_list() {
    let list = "custom/fx/F000000001.ffxreslist";
    let bytes = b"only-in-the-list.tif\r\n";
    let mut original = Bnd4::from_bytes(&binder(&[(1, 0)], &[(list, bytes)])).unwrap();
    original.files[1].id = 400017;
    original.files[1].flags |= sb_containers::binder::FileFlags::COMPRESSED;
    let w = world(&[("game", A, original.to_bytes().unwrap()), ("mod", A, binder(&[], &[]))]);
    let target = format!("project{A}");
    apply(&w, &analyse(&w, "", true)).unwrap();
    assert_eq!(w.save_all(), [A]);
    let empty = w.file(&target);
    assert!(w.names_in(&target).is_empty());
    w.undo();

    // Another file may have taken the old list's ID. A failed attempt must leave undo intact for a retry.
    let changed = bnd4(&[(400017, "other.bin", b"independent")]);
    w.write(&target, &changed);
    let report = w.save();
    assert!(report.saved.is_empty());
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(w.file(&target), changed);
    assert!(w.is_unsaved(w.main(1)));
    w.write(&target, &empty);
    assert_eq!(w.save_all(), [A]);
    let restored = Bnd4::from_bytes(&w.file(&target)).unwrap();
    assert_eq!(restored.files.len(), 2);
    assert_eq!(restored.files[1], original.files[1]);
    let reopened = World::new(ProjectType::ER, &w.files());
    reopened.read(|bank| assert_eq!(bank.get(1).unwrap().resource_list().content.as_deref(), Some(bytes.as_slice())));
}

#[test]
fn whole_source_only_removes_membership_in_shipped_binders_and_never_defaults_to_removing_edits() {
    let w = world(&[
        ("game", A, binder(&[(1, 3), (2, 4), (3, 5)], &[])),
        ("game", B, binder(&[(1, 3)], &[])),
        ("project", A, binder(&[(1, 3), (2, 14), (3, 5)], &[])),
        ("mod", A, binder(&[], &[])),
    ]);
    let single = analyse(&w, &format!("mod{A}"), true);
    assert_eq!(single["groups"], json!([]));
    let plan = analyse(&w, "", true);
    assert_eq!(row(&w, &plan, "f2")["cells"][1], "Mine");
    apply(&w, &plan).unwrap();
    let doc = w.main(1);
    w.read(|bank| {
        assert_eq!(bank.entry(doc).unwrap().binders().len(), 1);
        assert!(bank.get(2).is_some());
        assert!(bank.get(3).is_none());
    });
    w.undo();
    w.read(|bank| {
        assert_eq!(bank.entry(doc).unwrap().binders().len(), 2);
        assert!(bank.get(3).is_some());
    });
}

#[test]
fn matching_versions_and_deletion_conflicts_keep_their_documents() {
    // It is the older games that can have separate live versions of one effect ID.
    let files = |a: &str, b: &str| {
        bnd4(&[(1, "sfx/effect/f0000001.ffx", &sample(a)), (2, "sfx/effect/f0000002.ffx", &sample(b))])
    };
    let one = |name: &str| bnd4(&[(1, "sfx/effect/f0000001.ffx", &sample(name))]);
    let inputs = Files::from([
        (format!("game{DES_A}"), files("des_random3.bin", "des_random5.bin")),
        (format!("game{DES_B}"), one("des_random6.bin")),
        (format!("mod{DES_A}"), files("des_random3.bin", "des_v3.bin")),
        (format!("mod{DES_B}"), one("des_random5.bin")),
    ]);
    let w = World::new(ProjectType::DES, &inputs);
    let doc = w.main(2);
    w.presence(&[doc], false);
    let plan = analyse(&w, "", true);
    assert_eq!(plan["unresolved"], 1, "{plan}");
    call(&w, "fx/merge/choose", json!({"view":0,"run":plan["run"],"items":null,"choice":"Theirs"})).unwrap();
    apply(&w, &plan).unwrap();
    assert_eq!(w.main(2), doc);
    let bytes = |id| w.read(|bank| bank.source(id).unwrap().to_bytes().unwrap());
    assert_eq!(bytes(doc), w.effect_for(doc, &sample("des_v3.bin")).to_bytes().unwrap());
    let version = |path| {
        w.read(|bank| {
            bank.versions_of(bank.get(1).unwrap()).find(|e| e.binders()[0].path().as_str() == path).unwrap().id()
        })
    };
    let (a, b) = (version(DES_A), version(DES_B));
    assert_ne!(a, b);
    assert_eq!(bytes(a), sample("des_random3.bin"));
    assert_eq!(bytes(b), w.effect_for(b, &sample("des_random5.bin")).to_bytes().unwrap());
    w.undo();
    assert_eq!(bytes(a), sample("des_random3.bin"));
    assert_eq!(bytes(b), sample("des_random6.bin"));
    w.read(|bank| assert!(bank.get(2).is_none()));
}

#[test]
fn loose_folder_addition_requires_a_destination_and_never_removes_other_effects() {
    let w = world(&[
        ("game", A, binder(&[(1, 3), (2, 4)], &[])),
        ("loose", "/f000000001.fxr", fx(1, 7)),
        ("loose", "/sub/f000000003.fxr", fx(3, 8)),
    ]);
    let plan = analyse(&w, "loose", true);
    assert_eq!(plan["groups"].as_array().unwrap().len(), 2, "{plan}");
    let group = group(&plan, "f3");
    let details = call(&w, "fx/merge/details", json!({"view":0,"run":plan["run"],"group":group})).unwrap();
    assert_eq!(details["controls"][0]["key"], "binder");
    call(
        &w,
        "fx/merge/option",
        json!({"view":0,"run":plan["run"],"group":group,"key":"binder","value":"sfx/sfxbnd_commoneffects.ffxbnd"}),
    )
    .unwrap();
    apply(&w, &plan).unwrap();
    for (id, target) in [(1, 7), (2, 4), (3, 8)] {
        assert_eq!(current(&w, id).sfx_references, [target]);
    }
    w.undo();
    w.read(|bank| assert!(bank.get(3).is_none()));
}

#[test]
fn pending_resources_are_explicit_imports_and_survive_undo_and_save() {
    let file = "sfx/tex/s00012_a.tpf";
    let w = world(&[("game", A, binder(&[(1, 3)], &[(file, b"a")])), ("mod", A, binder(&[(1, 6)], &[(file, b"b")]))]);
    let plan = analyse(&w, "", false);
    apply(&w, &plan).unwrap();
    let pending = || w.read(|bank| bank.pending_resource(ResourceKind::Texture, "s00012_a").cloned());
    assert_eq!(&*pending().unwrap().bytes, b"b");
    w.undo();
    assert_eq!(current(&w, 1).sfx_references, [3]);
    assert!(pending().is_some());
    assert!(w.save().failed.is_empty());
    assert!(pending().is_none());
    assert_eq!(w.bytes_in(&format!("project{A}"), "s00012_a.tpf"), b"b");
}

#[test]
fn changed_resource_source_cannot_publish_different_bytes_or_partial_effect_edits() {
    let name = "sfx/model/s00023.flver";
    let w = world(&[("game", A, binder(&[(1, 3)], &[])), ("mod", A, binder(&[(1, 6)], &[(name, b"expected")]))]);
    let plan = analyse(&w, "", false);
    std::fs::write(w.folder.join(format!("mod{A}")), binder(&[(1, 6)], &[(name, b"replaced")])).unwrap();
    assert!(apply(&w, &plan).is_err());
    assert_eq!(current(&w, 1).sfx_references, [3]);
    w.read(|bank| assert_eq!(bank.pending_resources().len(), 0));
    w.host.shared.update(|s: &mut Settings| s.fx_editor.FxEditor_Merge_Bring_Resources = false);
    let plan = analyse(&w, "", false);
    apply(&w, &plan).unwrap();
    assert_eq!(current(&w, 1).sfx_references, [6]);
    w.read(|bank| assert_eq!(bank.pending_resources().len(), 0));
}

#[test]
fn a_held_effect_addition_is_removed_by_undo_after_saving() {
    let w = world(&[("game", A, binder(&[(1, 3)], &[])), ("mod", A, binder(&[(1, 4), (2, 5)], &[]))]);
    let target = format!("project{A}");
    apply(&w, &analyse(&w, "", false)).unwrap();
    w.project_files().before_checked_write(|_, check| {
        assert!(matches!(check, sb_project::vfs::WriteCheck::Edit));
        Err(sb_contract::AppError::new(ErrorCode::Held, "Review the effect binder"))
    });
    let report = w.save();
    assert_eq!(report.failed[0].error.code, ErrorCode::Held);
    assert!(!w.folder.join(&target).exists());
    assert!(w.is_unsaved(w.main(2)));
    w.before_write(|_| Ok(()));
    assert_eq!(w.save_all(), [A]);
    assert_eq!(w.bytes_in(&target, "f000000002.fxr"), fx(2, 5));
    let saved = w.file(&target);
    w.undo();
    // The merge never created a resource list. Undo may not delete a later addition by another editor.
    let changed = binder(&[(1, 4), (2, 5)], &[("sfx/list/F000000002.ffxreslist", b"independent")]);
    w.write(&target, &changed);
    let report = w.save();
    assert!(report.saved.is_empty());
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(w.file(&target), changed);
    w.write(&target, &saved);
    assert_eq!(w.save_all(), [A]);
    assert_eq!(w.names_in(&target), ["f000000001.fxr"]);
    assert_eq!(w.bytes_in(&target, "f000000001.fxr"), fx(1, 3));
}

#[test]
fn an_external_effect_with_a_newly_merged_id_keeps_its_bytes() {
    let base = binder(&[(1, 3)], &[]);
    let w =
        world(&[("game", A, base.clone()), ("project", A, base.clone()), ("mod", A, binder(&[(1, 4), (2, 5)], &[]))]);
    let target = format!("project{A}");
    apply(&w, &analyse(&w, "", false)).unwrap();
    for name in ["sfx/effect/f000000002.fxr", "other/F02.FXR", "sfx/list/F000000002.ffxreslist"] {
        let changed = binder(&[(1, 3)], &[(name, &fx(2, 9))]);
        w.write(&target, &changed);
        let report = w.save();
        assert!(report.saved.is_empty());
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(w.file(&target), changed);
        assert!(w.is_unsaved(w.main(2)));
    }
    w.write(&target, &base);
    assert_eq!(w.save_all(), [A]);
    assert_eq!(w.bytes_in(&target, "f000000002.fxr"), fx(2, 5));
}

#[test]
fn a_new_resource_in_the_destination_stops_the_whole_binder_and_allows_a_retry() {
    let name = "sfx/model/s00023.flver";
    let target = format!("project{A}");
    let w = world(&[
        ("game", A, binder(&[(1, 3)], &[])),
        ("project", A, binder(&[(1, 3)], &[])),
        ("mod", A, binder(&[(1, 6)], &[(name, b"import")])),
    ]);
    let plan = analyse(&w, "", false);
    apply(&w, &plan).unwrap();
    let pending = || w.read(|bank| bank.pending_resources().len());
    assert_eq!(pending(), 1);
    let changed = binder(&[(1, 3)], &[("personal/other/S00023.FLVER", b"keep me")]);
    w.write(&target, &changed);
    let report = w.save();
    assert!(report.saved.is_empty(), "{report:?}");
    assert_eq!(report.failed.len(), 1);
    let error = &report.failed[0].error;
    assert_eq!(error.code, ErrorCode::Conflict, "{error:?}");
    assert!(error.message.contains("s00023.flver"), "{error:?}");
    assert_eq!(w.file(&target), changed);
    assert!(w.is_unsaved(w.main(1)));
    assert_eq!(current(&w, 1).sfx_references, [6]);
    assert_eq!(pending(), 1);

    w.undo();
    assert_eq!(current(&w, 1).sfx_references, [3]);
    assert_eq!(pending(), 1, "the resource import is separate from the effect edit");
    w.write(&target, &binder(&[(1, 3)], &[("personal/other/s00024.flver", b"unrelated")]));
    assert_eq!(w.save_all(), [A]);
    assert_eq!(pending(), 0);
    assert_eq!(w.bytes_in(&target, "s00023.flver"), b"import");
    assert_eq!(w.bytes_in(&target, "s00024.flver"), b"unrelated");
    assert_eq!(w.bytes_in(&target, "f000000001.fxr"), fx(1, 3));
}

#[test]
fn replaced_resources_require_the_original_member_and_unambiguous_name() {
    let name = "sfx/tex/s00012_a.tpf";
    let other = "unreviewed/S00012_A.tpf";
    let target = format!("project{A}");
    let original = binder(&[(1, 3)], &[(name, b"old")]);
    let w = world(&[
        ("game", A, original.clone()),
        ("project", A, original),
        ("mod", A, binder(&[(1, 3)], &[(name, b"import")])),
    ]);
    let plan = analyse(&w, "", false);
    apply(&w, &plan).unwrap();
    for changed in [
        binder(&[(1, 3)], &[(name, b"new")]),
        binder(&[(1, 3)], &[(other, b"old")]),
        binder(&[(1, 3)], &[]),
        binder(&[(1, 3)], &[(name, b"old"), (other, b"personal")]),
    ] {
        w.write(&target, &changed);
        let report = w.save();
        assert!(report.saved.is_empty(), "{report:?}");
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(w.file(&target), changed);
        assert_eq!(w.read(|bank| bank.pending_resources().len()), 1);
    }
    w.write(&target, &binder(&[(1, 3)], &[(name, b"old"), ("unrelated.bin", b"keep me")]));
    assert_eq!(w.save_all(), [A]);
    assert_eq!(w.bytes_in(&target, "s00012_a.tpf"), b"import");
    assert_eq!(w.bytes_in(&target, "unrelated.bin"), b"keep me");
}

#[test]
fn new_binder_is_indexed_without_losing_open_changes_or_overwriting_existing_files() {
    let path = "/sfx/mod_special_720077.ffxbnd.dcx";
    let extra = binder(&[(1, 5), (7, 8)], &[]);
    let w = world(&[("game", A, binder(&[(1, 3)], &[])), ("mod", path, extra.clone())]);
    let doc = w.main(1);
    w.put(doc, &fx(1, 13));
    let plan = analyse(&w, "", true);
    assert_eq!(plan["extras"], json!([path]), "{plan}");
    let args = json!({"view":0,"run":plan["run"],"paths":[path]});
    let report = task(&w, "fx/merge/add-files", args).unwrap();
    assert_eq!(w.file(&format!("project{path}")), extra, "{report}");
    assert_eq!(current(&w, 1).sfx_references, [13]);
    assert_eq!(current(&w, 7).sfx_references, [8]);
    assert!(w.is_unsaved(doc));
    w.undo();
    assert_eq!(current(&w, 1).sfx_references, [3]);
    assert_eq!(current(&w, 7).sfx_references, [8]);
}

#[test]
fn full_mod_resolves_effect_and_resource_conflicts_unions_lists_and_avoids_id_collisions() {
    let w = world(&[("game", A, binder(&[(1, 3)], &[]))]);
    let cx = w.cx();
    let (base, left, right) = (fx(1, 3), fx(1, 4), fx(1, 5));
    let mods = [ModFile { name: "A", bytes: &left }, ModFile { name: "B", bytes: &right }];
    let input = MergeInput { path: "/sfx/one.ffxbnd/effect/f000000001.fxr", vanilla: Some(&base), mods: &mods };
    assert!(FxMerger.takes(input.path));
    let result = FxMerger
        .merge_with(&cx, input, &mut |c| {
            assert_eq!(c.reason, "Both_Changed");
            false
        })
        .unwrap();
    assert_eq!(result.bytes, left);
    assert_eq!(FxMerger.merge(&cx, input).unwrap().bytes, right);
    let input = MergeInput { vanilla: Some(&right), ..input };
    assert_eq!(FxMerger.merge(&cx, input).unwrap().bytes, left);
    let mods = [ModFile { name: "A", bytes: b"s88\r\ns13\r\n" }, ModFile { name: "B", bytes: b"S13\r\ns2\r\n" }];
    let input = MergeInput { path: "sfx/test.ffxbnd/f000000001.ffxreslist", vanilla: None, mods: &mods };
    assert_eq!(FxMerger.merge(&cx, input).unwrap().bytes, b"s88\r\ns13\r\ns2\r\n");
    let input = MergeInput { path: "sfx/test.ffxbnd.dcx/tex/s00003_a.tpf", ..input };
    assert!(FxMerger.takes(input.path));
    assert!(!FxMerger.takes("map/test.bnd/tex/s00003_a.tpf"));
    let result = FxMerger
        .merge_with(&cx, input, &mut |c| {
            assert_eq!(c.reason, "Resource_Added");
            true
        })
        .unwrap();
    assert_eq!(result.bytes, mods[1].bytes);
    let mut files = Bnd4::from_bytes(&binder(&[(1, 3), (2, 4)], &[("s00001.tpf", b"t")])).unwrap().files;
    files[2].id = 100000;
    let added = BinderFile { id: 1, name: Some("f000000003.fxr".into()), ..Default::default() };
    assert_eq!(w.read(|bank| free_id_for(&files, &added, bank.format()).unwrap()), 3);
}

#[test]
fn older_effect_formats_take_a_changed_copy_and_preserve_the_original_on_undo() {
    for (game, old, new) in [
        (ProjectType::DES, "des_empty.bin", "des_random3.bin"),
        (ProjectType::DS2, "ds2_random0.bin", "ds2_random8.bin"),
    ] {
        let (before, after) = (sample(old), sample(new));
        let path = if game == ProjectType::DES { DES_A } else { "/sfx/sfx9999.ffxbnd.dcx" };
        let effect = |bytes: &[u8]| bnd4(&[(1, "sfx/effect/f0000030.ffx", bytes)]);
        let files = Files::from([(format!("game{path}"), effect(&before)), (format!("mod{path}"), effect(&after))]);
        let w = World::new(game, &files);
        let doc = w.main(30);
        let plan = analyse(&w, "", false);
        let report = apply(&w, &plan).unwrap();
        let read = || w.read(|bank| bank.source(doc).unwrap().to_bytes().unwrap());
        assert_eq!(read(), w.effect_for(doc, &after).to_bytes().unwrap(), "{report}");
        w.undo();
        assert_eq!(read(), before);
    }
}

#[test]
fn loose_file_with_multiple_versions_can_be_brought_in_on_a_separate_id() {
    let w = world(&[
        ("game", A, binder(&[(1, 3)], &[])),
        ("game", B, binder(&[(1, 5)], &[])),
        ("loose", "/f000000001.fxr", fx(1, 7)),
    ]);
    let plan = analyse(&w, "loose/f000000001.fxr", true);
    assert_eq!(plan["unresolved"], 1, "{plan}");
    let group = group(&plan, "f1");
    let item = row(&w, &plan, "f1")["id"].clone();
    call(&w, "fx/merge/new-id", json!({"view":0,"run":plan["run"],"item":item,"value":"9"})).unwrap();
    call(
        &w,
        "fx/merge/option",
        json!({"view":0,"run":plan["run"],"group":group,"key":"binder","value":"sfx/sfxbnd_c2040.ffxbnd"}),
    )
    .unwrap();
    apply(&w, &plan).unwrap();
    assert_eq!(current(&w, 9).sfx_references, [7]);
    w.read(|bank| {
        assert_eq!(bank.get(9).unwrap().binders()[0].path().as_str(), B);
        // ER combines versions on load. Both original memberships must stay put.
        assert_eq!(bank.get(1).unwrap().binders().len(), 2);
    });
}
