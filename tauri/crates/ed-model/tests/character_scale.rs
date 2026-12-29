#[path = "character_scale/actions.rs"]
mod actions;
mod world;

use character_scale::{
    clips,
    havok::{cloth, Group},
    media,
};
use ed_model::character_scale;
use sb_assets::flver::flver2::Flver2;
use sb_containers::unwrap_dcx;
use sb_contract::ProjectType::*;
use sb_havok::{HavokDocument, HavokProfile};
use sb_io::{SoulsFile, Vector4};
use std::{fs, path::PathBuf};

fn reference(name: &str) -> Vec<u8> {
    fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/character-scale").join(name)).unwrap()
}
fn sample(crate_name: &str, name: &str) -> Vec<u8> {
    fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join(crate_name).join("tests/fixtures").join(name))
        .unwrap()
}
fn same_havok(doc: HavokDocument, name: &str) {
    let actual = doc.write().unwrap();
    let expected = reference(name);
    let recoded = HavokDocument::read(&expected, doc.profile, None).unwrap().write().unwrap();
    let mismatch = actual.iter().zip(&recoded).position(|(a, b)| a != b);
    assert_eq!(mismatch, None, "{name} diverged, sizes {} and {}", actual.len(), recoded.len());
    assert_eq!(actual.len(), recoded.len(), "{name}");
}
#[test]
fn physics_documents_match_linked_character_scale() {
    for g in [ER, AC6, SDT, DS3, BB] {
        for name in ["convex", "new"] {
            let file = format!("{}_{name}.hkx", g.folder().to_lowercase());
            let raw = sample("sb-collision", &format!("shapes/{file}"));
            let mut doc = HavokDocument::read(&raw, HavokProfile::from_game(g.folder()).unwrap(), None).unwrap();
            Group::Physics { scale_mass: name == "convex" }.apply(&mut doc.objects, 1.75);
            same_havok(doc, &file);
        }
    }
}
#[test]
fn exact_animation_scaling_matches_linked_character_scale() {
    for g in [ER, AC6, SDT, DS3, BB] {
        for kind in ["spline", "interleaved"] {
            let file = format!("{}_{kind}.hkx", g.folder().to_lowercase());
            let raw = sample("sb-resources", &format!("animation_data/clips/{file}.dcx"));
            let raw = unwrap_dcx(&raw, &Default::default()).unwrap().0;
            let mut doc = HavokDocument::read(&raw, HavokProfile::from_game(g.folder()).unwrap(), None).unwrap();
            assert!(clips::exact(&mut doc, 1.75).unwrap(), "{file}");
            same_havok(doc, &file);
        }
    }
}
#[test]
fn flver_and_time_act_match_linked_character_scale() {
    for game in [ER, NR, AC6, DS3, BB, SDT] {
        let expected: media::Distances =
            serde_json::from_slice(&reference(&format!("{}-distances.json", game.folder()))).unwrap();
        assert_eq!(media::distances(game).unwrap(), expected, "{game}");
    }
    for name in ["er.flver", "ds3.flver"] {
        let mut doc = Flver2::from_bytes(&sample("ed-maptools", &format!("port/{name}"))).unwrap();
        media::model(&mut doc, 1.75);
        assert_eq!(
            Flver2::from_bytes(&doc.to_bytes().unwrap()).unwrap(),
            Flver2::from_bytes(&reference(name)).unwrap(),
            "{name}"
        );
    }
}
#[test]
fn anisotropic_frames_match_linked_cloth_frame() {
    let expected: Vec<serde_json::Value> = serde_json::from_slice(&reference("frames.json")).unwrap();
    for (k, frame) in [-2, 0, 2].into_iter().zip(expected) {
        let mut matrix = std::array::from_fn(|i| {
            let x = (4 * i + 1) as f32;
            Vector4::new(x, x + 1., x + 2., x + 3.)
        });
        cloth::frame(&mut matrix, [1, 1, k], 1.75);
        for (i, row) in matrix.iter().enumerate() {
            let row: &Vector4 = row;
            for (j, v) in [row.x, row.y, row.z, row.w].into_iter().enumerate() {
                let want: f32 = serde_json::from_value(frame[format!("M{}{}", i + 1, j + 1)].clone()).unwrap();
                assert_eq!(v, want);
            }
        }
    }
}

#[test]
fn moved_id_blocks_time_act_ids_and_sound_bank_names() {
    use character_scale::{
        params::move_id,
        rename::{number, Rename},
    };
    use sb_scripts::tae::Tae;
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&reference("rows.json")).unwrap();
    for row in rows {
        let id = row["Id"].as_i64().unwrap() as i32;
        assert_eq!(move_id(id, 1234, 5678), row["Moved"].as_i64().map(|v| v as i32));
    }
    assert!(number("c001/").is_err());
    assert!(number("c12345").is_err());
    let rename = Rename::new("c1234", "c5678").unwrap();
    let mut file = Tae {
        id: 201234,
        skeleton_name: Some("c1234.hkx".into()),
        sib_name: Some("C1234_0.sib".into()),
        ..Default::default()
    };
    rename.time_act(&mut file).unwrap();
    assert_eq!(file.id, 205678);
    assert_eq!(file.skeleton_name.as_deref(), Some("c5678.hkx"));
    assert_eq!(file.sib_name.as_deref(), Some("c5678_0.sib"));
    let mut bank = *b"BKHD0123456789abcdef";
    rename.sound("cs_c1234.bnk", &mut bank);
    assert_eq!(bank.as_slice(), &reference("renamed.bnk"));
    let mut fmod = *b"ABC\0SPRJ_C1234/sprj_c1234.abc";
    rename.sound("sprj_c1234.fev", &mut fmod);
    assert_eq!(&fmod, b"ABC\0SPRJ_C5678/sprj_c5678.abc");
}

#[test]
fn shared_variations_bullets_camera_and_body_copies_match_the_linked_planner() {
    use character_scale::params::{Groups, Inputs};
    use sb_params::{Param, ParamDef, Value};
    use sb_settings::Assets;
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::Arc;
    let file: serde_json::Value = serde_json::from_slice(&reference("params.json")).unwrap();
    let mut params = BTreeMap::new();
    for row in file["Rows"].as_array().unwrap() {
        let table = row["Param"].as_str().unwrap();
        let p = params.entry(table).or_insert_with(|| {
            let xml = if table == "AtkParam_Npc" { "AtkParam" } else { table };
            let data = fs::read(Assets::path("PARAM").join("ER/Defs").join(format!("{xml}.xml"))).unwrap();
            let def = ParamDef::from_xml(&data, false).unwrap();
            Param::from_paramdef(Arc::new(def), false, 0).unwrap()
        });
        let mut r = p.new_row(row["Id"].as_i64().unwrap() as i32, None);
        for (key, v) in row["Fields"].as_object().unwrap() {
            let col = p.column(key).unwrap();
            let val = Value::F64(v.as_f64().unwrap()).convert(col.display_type(), col.is_bit_field()).unwrap();
            col.write(&mut r.data, false, &val).unwrap();
        }
        p.add_row(r).unwrap();
    }
    let tables = ["NpcParam", "NpcThinkParam", "BehaviorParam", "AtkParam_Npc", "LockCamParam", "BulletParam"];
    let think = params.get_mut("NpcThinkParam").unwrap();
    think.add_row(think.new_row(12350001, None)).unwrap();
    let source = Inputs {
        params: tables.iter().map(|&name| (name, &params[name])).collect(),
        characters: &BTreeSet::from([1234, 9876]),
    };
    assert_eq!(source.shared(1234), ["c9876"]);
    assert!(!source.blocks(1234).free(1235));
    assert!(source.blocks(1234).free(1236));
    assert!(source.blocks(1234).free(5678));
    assert!(!source.blocks(1234).free(9876));
    for (key, target) in [("Direct", None), ("Copy", Some(5678))] {
        let mut plan = source.plan(1234, target, 1.75, Groups::default()).unwrap();
        let stats = &plan.stats;
        let total =
            stats.npc_copies + stats.think_copies + stats.attack_forks + stats.camera_forks + stats.behavior_copies;
        assert_eq!(total, file[key]["Copies"].as_array().unwrap().len());
        if target.is_some() {
            assert_eq!((stats.variation_forks, stats.behavior_copies), (2, 5));
            assert!(stats.body_ids.is_empty());
        } else {
            assert_eq!((stats.variation_forks, stats.behavior_copies), (1, 2));
            assert_eq!(stats.body_ids, [12340000, 12340001, 98760001]);
        }
        for c in file[key]["Copies"].as_array().unwrap() {
            let name = tables.into_iter().find(|name| c["Param"] == *name).unwrap();
            let index = params[name].index_of_id(c["Id"].as_i64().unwrap() as i32).unwrap();
            let row = plan.rows.remove(&(name, index)).unwrap();
            assert_eq!(row.new, c["NewId"].as_i64().map(|id| id as i32));
            assert_eq!(row.fields.len(), c["Fields"].as_object().unwrap().len(), "{key} {name} {index}");
            for (field, v) in c["Fields"].as_object().unwrap() {
                assert_eq!(row.fields[field].to_f64().unwrap(), v.as_f64().unwrap(), "{key} {name} {field}");
            }
        }
        for c in file[key]["Edits"].as_array().unwrap() {
            let name = tables.into_iter().find(|name| c["Param"] == *name).unwrap();
            let index = params[name].index_of_id(c["Id"].as_i64().unwrap() as i32).unwrap();
            let row = plan.rows.get_mut(&(name, index)).unwrap();
            let field = c["Field"].as_str().unwrap();
            assert_eq!(
                row.fields.remove(field).unwrap().to_f64().unwrap(),
                c["Value"].as_f64().unwrap(),
                "{key} {name} {field}"
            );
        }
        assert!(plan.rows.values().all(|r| r.fields.is_empty() && r.new.is_none()));
    }
}

#[test]
fn scale_must_keep_inertia_and_inverse_area_powers_finite() {
    use character_scale::plan::valid_scale;
    for value in [-1., 0., f32::NAN, f32::INFINITY, 1e-30, 1e30] {
        assert!(!valid_scale(value));
    }
    for value in [0.25, 1., 10.] {
        assert!(valid_scale(value));
    }
}

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-model/character_scale", character_scale::register);
}
