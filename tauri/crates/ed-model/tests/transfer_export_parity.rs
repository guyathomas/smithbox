//! `tests/fixtures/transfer_export.json` is made by `parity-app/Generators/VisualModelTransferExport.cs`: random models, what Data
//! Transfer takes out of them and puts into them, and their OBJ files.

mod world;

use std::path::Path;

use base64::prelude::{Engine, BASE64_STANDARD};
use ed_model::model_core::transfer::TransferFile;
use ed_model::model_core::{history, show_model};
use ed_model::transfer_export::*;
use sb_assets::flver::flver2::Flver2;
use sb_contract::ProjectType;
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_project::vfs::Text;
use sb_settings::ModelExportAxis;
use serde::Deserialize;
use world::*;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Cases {
    models: Vec<String>,
    extracts: Vec<Extract>,
    copies: Vec<Copy>,
    objs: Vec<Obj>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Extract {
    model: usize,
    dummies: Vec<usize>,
    materials: Vec<usize>,
    json: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Copy {
    model: usize,
    data: String,
    missing_bone: MissingBone,
    materials: MaterialMode,
    ref_id_offset: i32,
    copy_gx: bool,
    /// None when there was nothing to do.
    label: Option<String>,
    dummies_added: usize,
    materials_added: usize,
    materials_replaced: usize,
    gx_lists_added: usize,
    skipped_dummies: Vec<String>,
    result: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Obj {
    model: usize,
    forward: i32,
    up: i32,
    mirror: [bool; 3],
    flip: bool,
    wanted: Vec<bool>,
    obj: String,
    mtl: String,
}

fn cases() -> (Vec<Flver2>, Cases) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/transfer_export.json");
    let cases: Cases = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let models = cases.models.iter().map(|model| Flver2::from_bytes(&BASE64_STANDARD.decode(model).unwrap()).unwrap());
    (models.collect(), cases)
}

#[test]
fn takes_the_same_out_of_a_model() {
    let (models, cases) = cases();
    for (index, case) in cases.extracts.iter().enumerate() {
        let taken = Taken { dummies: &case.dummies, materials: &case.materials };
        let json = extract(&models[case.model], taken, "c1000", "SDT").write().unwrap();
        assert_eq!(
            String::from_utf8(json).unwrap(),
            case.json.replace('\n', sb_settings::json::NEWLINE),
            "case {index}"
        );
    }
}

#[test]
fn puts_the_same_into_a_model() {
    let (models, cases) = cases();
    let named: Vec<_> = (0..).zip(models).map(|(index, model)| (format!("c1000_{index}"), model)).collect();
    let file: Vec<_> = named.iter().map(|(name, model)| (&name[..], model.clone())).collect();
    let world = World::of(ProjectType::SDT, &[("chr/c1000.chrbnd.dcx", binder(&file))], &[]);
    let file = world.file("c1000");
    // The file is read without an error, so there is nothing to say
    let text: Text = std::sync::Arc::new(|key, _| key.to_owned());
    for (index, case) in cases.copies.iter().enumerate() {
        let doc = show_model(&world.cx(), 0, file, &named[case.model].0).unwrap().unwrap();
        let data = TransferFile::read(case.data.as_bytes(), &text).unwrap();
        let options = CopyOptions {
            missing_bone: case.missing_bone,
            id_offset: case.ref_id_offset,
            materials: case.materials,
            copy_gx: case.copy_gx,
        };
        let (step, report) = world.read(|project| plan(project, doc, &data, &options)).unwrap();
        let counts = [report.dummies, report.materials_added, report.materials_replaced, report.gx_lists];
        let expected = [case.dummies_added, case.materials_added, case.materials_replaced, case.gx_lists_added];
        assert_eq!(counts, expected, "case {index}");
        assert_eq!(report.skipped, case.skipped_dummies, "case {index}");
        assert_eq!(step.is_some(), case.label.is_some(), "case {index}");

        let bytes = || world.doc(doc, |doc| doc.flver().to_bytes().unwrap());
        let expected = BASE64_STANDARD.decode(&case.result).unwrap();
        let Some(step) = step else {
            assert!(bytes() == expected, "case {index}");
            continue;
        };
        let before = bytes();
        world.edit(|project| project.execute(history(0), Box::new(step)));
        assert_eq!(Some(world.last_step(0)), case.label, "case {index}");
        assert!(bytes() == expected, "case {index} makes another model");
        world.edit(|project| project.undo(history(0)));
        assert!(bytes() == before, "case {index} isn't undone");
        world.edit(|project| project.redo(history(0)));
        assert!(bytes() == expected, "case {index} isn't redone");
        world.edit(|project| project.undo(history(0)));
    }
}

#[test]
fn writes_the_same_obj_files() {
    let (models, cases) = cases();
    for (index, case) in cases.objs.iter().enumerate() {
        let options = ObjOptions {
            forward: ModelExportAxis(case.forward),
            up: ModelExportAxis(case.up),
            mirror: case.mirror,
            flip_uvs: case.flip,
        };
        let transform = transform_to(&options).unwrap();
        let (obj, mtl) =
            convert(&models[case.model], &transform, options.flip_uvs, "c1000.mtl", |mesh| case.wanted[mesh]);
        for (line, (ours, theirs)) in obj.lines().zip(case.obj.lines()).enumerate() {
            assert_eq!(ours, theirs, "case {index}, line {line}");
        }
        assert_eq!(obj, case.obj, "case {index}");
        assert_eq!(mtl, case.mtl, "case {index}");
    }
}
