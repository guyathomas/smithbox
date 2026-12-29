//! Exercise the commands registered in the actual model host, including its
//! document history, file locator and shared VFS.
#[path = "parameter_edits.rs"]
mod parameter_edits;

use super::world::{bank, World};
use ed_model::{
    character_scale::params::Groups,
    model_core::{history, ObjectKind},
    model_edits::{EditFields, FieldEdit},
};
use sb_contract::{DocId, ErrorCode};
use sb_edit::Edit;
use sb_project::vfs::ProjectFiles;
use serde_json::{json, Value};
use std::fs;

const PREVIEW: &str = "model/character-scale/preview";
const APPLY: &str = "model/character-scale/apply";
const MODEL: &str = "chr/c1000.chrbnd.dcx";
const COPY: &str = "chr/c1001.chrbnd.dcx";

fn request(doc: DocId, target: Option<&str>) -> Value {
    json!({"doc":doc, "view":0, "target":target, "models":true, "scale":2., "scaleMass":true,
        "skeleton":true, "clips":true, "behavior":true,"timeActs":true, "ragdoll":true, "cloth":true, "groups":Groups::default()})
}

fn preview(w: &World, doc: DocId, target: Option<&str>) -> Value {
    let request = request(doc, target);
    let plan: Value = w.task(PREVIEW, request.clone()).unwrap();
    assert_eq!(plan["refusals"], json!([]));
    assert_eq!(plan["files"].as_array().unwrap().len(), 1);
    assert_eq!(plan["contents"]["models"], 1);
    assert!(!plan["hasParams"].as_bool().unwrap());
    assert_eq!(plan["character"], target.map_or("c1000", |_| "c1001"));
    json!({"request":request,"token":plan["token"]})
}

#[test]
fn a_new_character_is_visible_in_the_bank_and_an_in_place_scale_reload_is_clean() {
    let (w, doc) = World::with_model();
    let current: Value = w.call("model/character-scale/current", json!(0)).unwrap();
    assert_eq!(current, json!({"character":"c1000","doc":doc}));
    let point = |doc| w.doc(doc, |m| m.flver().nodes[1].translation);
    let start = point(doc);
    assert_ne!(start, sb_io::Vector3::ZERO);
    let copy = preview(&w, doc, Some(""));
    let result: Value = w.task(APPLY, copy.clone()).unwrap();
    assert_eq!(result["copyContainer"], w.file("c1001"));
    assert_eq!(result["warnings"], json!([]));
    assert_eq!(point(doc), start);
    assert!(!w.folder.join("project").join(MODEL).exists());
    let bytes = w.saved(COPY);
    assert!(w.task::<Value>(APPLY, copy).is_err());
    assert_eq!(w.saved(COPY), bytes);
    let scaled: Value = w.task(APPLY, preview(&w, doc, None)).unwrap();
    assert_eq!(scaled["models"], 1);
    assert_eq!(scaled["warnings"], json!([]));
    assert_eq!(w.view(0, |v| v.model()), Some(doc));
    assert_eq!(point(doc), start * 2.);
    assert!(!w.is_unsaved(doc));
    let target = w.show(0, "c1001").unwrap().unwrap();
    assert_eq!(point(target), start * 2.);
}

#[test]
fn changed_files_dirty_model_and_tampered_options_stop_before_publication() {
    let (w, doc) = World::with_model();
    let before = preview(&w, doc, Some("c1001"));
    let mut altered = before.clone();
    altered["request"]["scale"] = json!(1.25);
    assert_eq!(w.task::<Value>(APPLY, altered).unwrap_err().code, ErrorCode::Conflict);

    let script = w.folder.join("project/action/script/c1000.hks");
    fs::create_dir_all(script.parent().unwrap()).unwrap();
    fs::write(&script, b"opaque data").unwrap();
    assert_eq!(w.task::<Value>(APPLY, before).unwrap_err().code, ErrorCode::Conflict);
    let request = request(doc, None);
    let direct: Value = w.task(PREVIEW, request.clone()).unwrap();
    w.edit(|p| {
        let material = bank(p).open(doc)?.objects(ObjectKind::Material)[0];
        let edit = FieldEdit::set_field(material, "Name", "Edited".to_owned());
        let change = EditFields::new(p, doc, vec![edit])?.unwrap();
        p.execute(history(0), Box::new(change))
    });
    assert!(w.is_unsaved(doc));
    assert!(w.task::<Value>(APPLY, json!({"request":request,"token":direct["token"]})).is_err());
    assert_eq!(w.doc(doc, |m| m.flver().materials[0].name.clone()), "Edited");
    for path in [MODEL, COPY, "action/script/c1001.hks"] {
        assert!(!w.folder.join("project").join(path).exists());
    }
}

#[test]
fn new_destination_during_staging_keeps_the_other_writers_file() {
    let (w, doc) = World::with_model();
    let destination = w.folder.join("project").join(COPY);
    fs::create_dir_all(destination.parent().unwrap()).unwrap();
    let plan = preview(&w, doc, Some(""));
    w.read(|p| {
        p.parts.get::<ProjectFiles>().unwrap().before_write(move |_| {
            fs::write(&destination, b"Another save")?;
            Ok(())
        })
    });
    assert_eq!(w.task::<Value>(APPLY, plan).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(w.saved(COPY), b"Another save");
}

#[test]
fn orphan_character_binders_reserve_the_id_but_similar_names_do_not() {
    use super::world::{binder, model};
    let w = World::new(&[
        (MODEL, binder(&[("c1000", model())])),
        ("chr/C1001_Div00.ANIBND.DCX", vec![1]),
        ("chr/c1002.anibnd", vec![2]),
        ("chr/c1003.behbnd.dcx", vec![3]),
        ("chr/c1004x_div00.anibnd.dcx", vec![4]),
        ("chr/c1004.anibnd.dcx.bak", vec![5]),
    ]);
    let doc = w.show(0, "c1000").unwrap().unwrap();
    for id in ["c1001", "c1002", "c1003"] {
        assert_eq!(w.task::<Value>(PREVIEW, request(doc, Some(id))).unwrap_err().code, ErrorCode::Conflict);
    }
    let args = request(doc, Some(""));
    let plan: Value = w.task(PREVIEW, args.clone()).unwrap();
    assert_eq!(plan["character"], "c1004");
    let result: Value = w.task(APPLY, json!({"request":args, "token":plan["token"]})).unwrap();
    assert_eq!(result["copyContainer"], w.file("c1004"));
    assert!(!w.folder.join("project").join(COPY).exists());
}

#[test]
fn a_split_arriving_during_copy_stays_separate_from_the_new_character() {
    let (w, doc) = World::with_model();
    let plan = preview(&w, doc, Some("c1001"));
    let split = "chr/c1001_a00_hi.anibnd.dcx";
    let destination = w.folder.join("project").join(split);
    fs::create_dir_all(destination.parent().unwrap()).unwrap();
    w.read(|p| {
        p.parts.get::<ProjectFiles>().unwrap().before_write(move |_| {
            fs::write(&destination, b"Earlier animation set")?;
            Ok(())
        })
    });
    assert_eq!(w.task::<Value>(APPLY, plan).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(w.saved(split), b"Earlier animation set");
    assert!(!w.folder.join("project").join(COPY).exists());
}

fn with_animation() -> (World, DocId) {
    use super::world::{binder, model};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../sb-resources/tests/fixtures/animation_data/anibnds/sdt/chr");
    let w = World::of(
        sb_contract::ProjectType::SDT,
        &[
            ("chr/c1000.chrbnd.dcx", binder(&[("c1000", model())])),
            ("chr/c1000.anibnd.dcx", fs::read(root.join("c0000.anibnd.dcx")).unwrap()),
        ],
        &[],
    );
    let doc = w.show(0, "c1000").unwrap().unwrap();
    (w, doc)
}

#[test]
fn animation_only_edit_refreshes_the_view_without_publishing_the_model() {
    use std::sync::Arc;
    let (w, doc) = with_animation();
    let old = w.doc(doc, |m| m.flver().clone());
    let mut args = request(doc, None);
    args["models"] = json!(false);
    let plan: Value = w.task(PREVIEW, args.clone()).unwrap();
    assert_eq!(plan["refusals"], json!([]));
    assert!(!plan["files"].to_string().contains("chrbnd"));
    let done: Value = w.task(APPLY, json!({"request":args,"token":plan["token"]})).unwrap();
    assert!(done["skeletonBones"].as_u64().unwrap() > 0);
    assert!(done["clips"].as_u64().unwrap() > 0, "{done}");
    assert_eq!(done["models"], 0);
    assert!(!w.folder.join("project/chr/c1000.chrbnd.dcx").exists());
    assert!(w.folder.join("project/chr/c1000.anibnd.dcx").exists());
    w.doc(doc, |m| {
        assert!(!Arc::ptr_eq(&old, m.flver()));
        assert_eq!(&old, m.flver());
    });
    assert!(!w.is_unsaved(doc));
}

#[test]
fn an_open_animation_set_cannot_be_replaced_and_a_dirty_set_cannot_be_copied() {
    use sb_edit::{DocKey, UnsavedRule};
    let (w, doc) = with_animation();
    let review = |target| {
        let args = request(doc, target);
        let plan: Value = w.task(PREVIEW, args.clone()).unwrap();
        assert_eq!(plan["refusals"], json!([]));
        json!({"request":args,"token":plan["token"]})
    };
    let replace = review(None);
    let copy = review(Some("c1001"));
    // Same key as AnimationBank::open, with the set held by a different view.
    let clips = w.edit(|p| p.open_doc(DocKey::new("animation", "C1000"), UnsavedRule::Differs));
    let err = w.task::<Value>(APPLY, replace).unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
    assert!(err.message.contains("Animation Editor"));
    assert!(!w.folder.join("project/chr/c1000.anibnd.dcx").exists());
    assert!(!w.folder.join("project").join(MODEL).exists());

    w.edit(|p| {
        p.mark_unsaved(clips);
        Ok(())
    });
    let err = w.task::<Value>(APPLY, copy).unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
    assert!(err.message.contains("Animation Editor"));
    assert!(!w.folder.join("project/chr/c1001.anibnd.dcx").exists());
    assert!(!w.folder.join("project").join(COPY).exists());
    assert!(w.is_unsaved(clips));
}

#[test]
fn model_only_scale_does_not_block_on_an_unrelated_open_animation_set() {
    use sb_edit::{DocKey, UnsavedRule};
    let (w, doc) = with_animation();
    let mut args = request(doc, None);
    for key in ["skeleton", "clips", "behavior", "timeActs"] {
        args[key] = json!(false);
    }
    let plan: Value = w.task(PREVIEW, args.clone()).unwrap();
    assert_eq!(plan["refusals"], json!([]));
    let clips = w.edit(|p| p.open_doc(DocKey::new("animation", "c1000"), UnsavedRule::Differs));
    let done: Value = w.task(APPLY, json!({"request":args,"token":plan["token"]})).unwrap();
    assert_eq!(done["models"], 1);
    assert!(!w.folder.join("project/chr/c1000.anibnd.dcx").exists());
    assert!(w.folder.join("project").join(MODEL).exists());
    assert!(!w.is_unsaved(clips));
}
