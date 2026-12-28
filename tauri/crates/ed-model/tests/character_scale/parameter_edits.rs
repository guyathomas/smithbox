//! Use a real writable gameparam bank, including references shared by another character.
use super::{request, World, APPLY, COPY, MODEL, PREVIEW};
use crate::world::{binder, model};
use ed_param::bank::{ParamBanks, ParamEditor};
use ed_param::edit_core::{FieldEdit, ParamField, SetFields, HISTORY};
use sb_containers::{binder::FileFlags, BinderFile, Bnd4};
use sb_contract::{AppError, DocId, Editor, ErrorCode, SaveScope};
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_params::{Param, ParamDef};
use sb_project::vfs::ProjectFiles;
use sb_settings::Assets;
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, sync::Arc};

const PARAMS: &str = "param/gameparam/gameparam.parambnd.dcx";
type Row<'a> = (i32, &'a [(&'a str, &'a str)]);

fn with_params() -> (World, DocId) {
    let mut files = vec![];
    let mut table = |name: &str, definition: &str, rows: &[Row<'_>]| {
        let xml = fs::read(Assets::path("PARAM").join(format!("SDT/Defs/{definition}.xml"))).unwrap();
        let def = Arc::new(ParamDef::from_xml(&xml, true).unwrap());
        let mut param = Param::from_paramdef(def, false, 0).unwrap();
        for (index, &(id, fields)) in rows.iter().enumerate() {
            param.add_row(param.new_row(id, Some(format!("Row {id}")))).unwrap();
            for &(field, value) in fields {
                let col = *param.column(field).unwrap();
                param.set_value(index, &col, &col.parse_value(value).unwrap()).unwrap();
            }
        }
        files.push(BinderFile::new(
            FileFlags::FLAG1,
            files.len() as i32,
            Some(format!("{name}.param")),
            param.to_bytes().unwrap(),
        ));
    };
    table(
        "NpcParam",
        "NpcParam",
        &[
            (10_000_000, &[("hitHeight", "2"), ("lockCameraParamId", "10"), ("behaviorVariationId", "10000")]),
            (10_100_000, &[("hitHeight", "3"), ("lockCameraParamId", "10"), ("behaviorVariationId", "10000")]),
        ],
    );
    table("NpcThinkParam", "NpcThinkParam", &[(10_000_000, &[])]);
    table(
        "BehaviorParam",
        "BehaviorParam",
        &[
            (110_000_001, &[("variationId", "10000"), ("refType", "0"), ("refId", "50")]),
            (110_000_002, &[("variationId", "10000"), ("refType", "1"), ("refId", "60")]),
        ],
    );
    table("AtkParam_Npc", "AtkParam", &[(50, &[("hit0_Radius", "3")])]);
    table("LockCamParam", "LockCamParam", &[(10, &[("camDistTarget", "4")])]);
    let params = Bnd4 { files, ..Bnd4::default() }.to_bytes().unwrap();
    let w = World::new(&[
        (MODEL, binder(&[("c1000", model())])),
        ("chr/c1010.chrbnd.dcx", binder(&[("c1010", model())])),
        (PARAMS, params),
    ]);
    ParamEditor.load(&w.cx()).unwrap();
    let doc = w.show(0, "c1000").unwrap().unwrap();
    (w, doc)
}

fn review(w: &World, doc: DocId, target: Option<&str>) -> Value {
    let request = request(doc, target);
    let plan: Value = w.task(PREVIEW, request.clone()).unwrap();
    assert_eq!(plan["refusals"], json!([]));
    assert_eq!(plan["hasParams"], true);
    assert_eq!(plan["params"]["variationForks"], 1);
    assert_eq!(plan["params"]["behaviorCopies"], 2);
    json!({"request":request, "token":plan["token"]})
}

fn rows(w: &World) -> BTreeMap<String, Vec<u8>> {
    w.read(|p| {
        p.parts
            .get::<ParamBanks>()
            .unwrap()
            .primary
            .docs()
            .map(|d| (d.name.clone(), d.param().to_bytes().unwrap()))
            .collect()
    })
}

fn check_links(w: &World, npc: i32, variation: i32) {
    w.read(|p| {
        let bank = &p.parts.get::<ParamBanks>().unwrap().primary;
        let field = |name: &str, id: i32, key: &str| {
            let table = bank.get(name).unwrap().param();
            let index = table.index_of_id(id).unwrap();
            table.value(index, table.column(key).unwrap()).unwrap().to_f64().unwrap()
        };
        assert_eq!(field("NpcParam", npc, "hitHeight"), 4.);
        assert_eq!(field("NpcParam", npc, "behaviorVariationId"), f64::from(variation));
        assert_eq!(field("NpcParam", npc, "lockCameraParamId"), 11.);
        assert_eq!(field("NpcParam", 10_100_000, "behaviorVariationId"), 10_000.);
        assert_eq!(field("NpcParam", 10_100_000, "lockCameraParamId"), 10.);
        assert_eq!(field("BehaviorParam", 110_000_001, "refId"), 50.);
        let prefix = (100_000 + variation) * 1000;
        assert_eq!(field("BehaviorParam", prefix + 1, "refId"), 51.);
        assert_eq!(field("BehaviorParam", prefix + 2, "refId"), 60.);
        assert_eq!(field("AtkParam_Npc", 50, "hit0_Radius"), 3.);
        assert_eq!(field("AtkParam_Npc", 51, "hit0_Radius"), 6.);
        assert_eq!(field("LockCamParam", 10, "camDistTarget"), 4.);
        assert_eq!(field("LockCamParam", 11, "camDistTarget"), 8.);
        if npc != 10_000_000 {
            assert_eq!(field("NpcParam", 10_000_000, "hitHeight"), 2.);
            assert_eq!(field("NpcParam", npc, "normalChangeTexChrId"), 1000.);
            assert!(bank.get("NpcThinkParam").unwrap().param().contains_row(npc));
        }
    });
}

#[test]
fn copy_undo_redo_and_save_keep_all_param_links_together() {
    let (w, doc) = with_params();
    let before = rows(&w);
    let result: Value = w.task(APPLY, review(&w, doc, Some("c1001"))).unwrap();
    assert_eq!(result["paramsChanged"], true);
    let copied = w.saved(COPY);
    assert!(!w.folder.join("project").join(PARAMS).exists());
    assert_eq!(w.read(|p| p.steps(HISTORY).undo.len()), 1);
    assert_eq!(w.read(|p| p.documents().unsaved("param").count()), 5);
    check_links(&w, 10_010_000, 10_010);
    let after = rows(&w);
    w.edit(|p| p.undo(HISTORY)).unwrap();
    assert_eq!(rows(&w), before);
    assert_eq!(w.read(|p| p.documents().unsaved("param").count()), 0);
    assert_eq!(w.saved(COPY), copied);
    w.edit(|p| p.redo(HISTORY)).unwrap();
    assert_eq!(rows(&w), after);
    let report = ParamEditor.save(&w.cx(), SaveScope::All).unwrap();
    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(w.read(|p| p.documents().unsaved("param").count()), 0);
    assert!(w.folder.join("project").join(PARAMS).exists());
    ParamEditor.load(&w.cx()).unwrap();
    check_links(&w, 10_010_000, 10_010);
}

#[test]
fn held_in_place_scaling_rolls_back_and_requires_a_complete_tool_retry() {
    use sb_project::vfs::WriteCheck;

    let (w, doc) = with_params();
    let before = rows(&w);
    let point = w.doc(doc, |m| m.flver().nodes[1].translation);
    let files = w.read(|p| p.parts.get::<ProjectFiles>().unwrap().clone());
    files.before_checked_write(|_, check| {
        assert!(matches!(check, WriteCheck::Edit));
        Err(AppError::new(ErrorCode::Held, "Review this character"))
    });
    assert_eq!(w.task::<Value>(APPLY, review(&w, doc, None)).unwrap_err().code, ErrorCode::Held);
    assert_eq!(rows(&w), before);
    assert_eq!(w.doc(doc, |m| m.flver().nodes[1].translation), point);
    assert!(!w.folder.join("project").join(MODEL).exists());
    files.before_write(|_| Ok(()));
    let _: Value = w.task(APPLY, review(&w, doc, None)).unwrap();
    assert_eq!(w.doc(doc, |m| m.flver().nodes[1].translation), point * 2.);
    check_links(&w, 10_000_000, 10_001);
}

#[test]
fn stale_review_and_failed_write_preserve_a_prior_parameter_edit() {
    let (w, doc) = with_params();
    let stale = review(&w, doc, Some("c1001"));
    w.edit(|p| {
        let table = p.parts.get::<ParamBanks>()?.primary.get("NpcParam").unwrap();
        let edit = FieldEdit {
            row: table.row_uid(1),
            field: ParamField::Column(*table.param().column("hitHeight").unwrap()),
            value: sb_params::Value::F32(5.),
        };
        let change = SetFields::new(p, vec![edit])?.unwrap();
        p.execute(HISTORY, Box::new(change))
    });
    let before = rows(&w);
    assert_eq!(w.task::<Value>(APPLY, stale).unwrap_err().code, ErrorCode::Conflict);
    assert!(!w.folder.join("project").join(COPY).exists());
    let files = w.read(|p| p.parts.get::<ProjectFiles>().unwrap().clone());
    files.before_write(|_| Err(AppError::invalid("full disk")));
    let error = w.task::<Value>(APPLY, review(&w, doc, None)).unwrap_err();
    assert!(error.message.contains("full disk"), "{error:?}");
    assert!(!w.folder.join("project").join(MODEL).exists());
    assert_eq!(rows(&w), before);
    assert_eq!(w.read(|p| p.steps(HISTORY).undo.len()), 1);
    assert_eq!(w.read(|p| p.documents().unsaved("param").count()), 1);
    files.before_write(|_| Ok(()));
    let _: Value = w.task(APPLY, review(&w, doc, None)).unwrap();
    check_links(&w, 10_000_000, 10_001);
    assert_eq!(w.read(|p| p.steps(HISTORY).undo.len()), 2);
    w.edit(|p| p.undo(HISTORY)).unwrap();
    assert_eq!(rows(&w), before);
    assert_eq!(w.read(|p| p.documents().unsaved("param").count()), 1);
}
