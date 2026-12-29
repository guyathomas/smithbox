use super::*;
use ed_param::edit_core::HISTORY;
use sb_edit::Edit;

fn row(c: &Client, index: i32, vanilla: bool) -> GetParamRowResponse {
    c.call("GetParamRow", GetParamRowRequest { param_name: "Bullet".into(), row_index: index, vanilla })
}
fn life(c: &Client, index: i32) -> String {
    row(c, index, false).values.into_iter().find(|field| field.internal_name == "life").unwrap().value
}
fn set(c: &Client, index: i32, value: &str) -> SetParamCellResponse {
    c.call(
        "SetParamCell",
        SetParamCellRequest {
            param_name: "Bullet".into(),
            field_name: "life".into(),
            row_index: index,
            value: value.into(),
        },
    )
}
fn undo(w: &World) {
    w.host
        .edit_project(w.project(), |p| {
            assert!(p.undo(HISTORY)?.is_some());
            Ok(())
        })
        .unwrap()
}

#[test]
fn absolute_rows_duplicate_ids_vanilla_and_guarded_changes_use_the_param_editor() {
    let w = World::without_server(register);
    w.open();
    let c = client(&w);
    let names: ListParamsResponse = c.call("ListParams", ListParamsRequest {});
    let param_name = "Bullet".to_owned();
    assert!(names.param_names.contains(&param_name));
    let desc: DescribeParamResponse = c.call("DescribeParam", DescribeParamRequest { param_name: param_name.clone() });
    assert!(!desc.param_type.is_empty());
    assert!(desc.fields.iter().any(|f| f.internal_name == "life" && f.def_type == "f32"));
    let rows: ListParamRowsResponse =
        c.call("ListParamRows", ListParamRowsRequest { param_name: param_name.clone(), vanilla: false });
    assert_eq!(rows.rows.len(), desc.row_count as usize);
    assert!(rows.rows.iter().enumerate().all(|(i, row)| row.index == i as i32));
    let dup: GetParamRowsResponse =
        c.call("GetParamRows", GetParamRowsRequest { param_name: param_name.clone(), row_id: 100, vanilla: false });
    assert!(dup.count >= 2);
    assert_eq!(dup.count, dup.rows.len() as i32);
    assert_eq!(
        dup.rows.iter().map(|r| r.row_index).collect::<Vec<_>>(),
        rows.rows.iter().filter(|r| r.id == 100).map(|r| r.index).collect::<Vec<_>>()
    );
    let (first, index) = (dup.rows[0].row_index, dup.rows[1].row_index);
    let first_value = life(&c, first);
    let old = life(&c, index);
    let vanilla = row(&c, index, true);
    assert!(!vanilla.values.is_empty());
    assert!(row(&c, -1, false).values.is_empty());
    w.host
        .edit_project(w.project(), |p| {
            use ed_param::{
                bank::ParamBanks,
                edit_core::{FieldEdit, ParamField, SetFields},
            };
            let doc = p.parts.get::<ParamBanks>()?.primary.get("Bullet").unwrap();
            let field = ParamField::of(doc.param(), "life").unwrap();
            let row = doc.row_uid(index as usize);
            let action =
                SetFields::new(p, vec![FieldEdit { field, row, value: sb_params::Value::F32(42.5) }])?.unwrap();
            p.live(HISTORY, Box::new(action))?;
            Ok(())
        })
        .unwrap();
    assert!(!set(&c, index, "not a number").success);
    assert_eq!(life(&c, index), "42.5");
    let changed = set(&c, index, "42.5");
    assert!(changed.success, "{}", changed.message);
    assert_eq!(life(&c, index), "42.5");
    assert_eq!(life(&c, first), first_value);
    assert_eq!(row(&c, index, true), vanilla);
    assert!(set(&c, index, "42.5").message.contains("already"));
    for value in ["not a number", "NaN", "1e300"] {
        assert!(!set(&c, index, value).success);
    }
    assert!(!set(&c, desc.row_count, "42").success);
    undo(&w);
    assert_eq!(life(&c, index), old);
    let invalid: ExecuteMassEditResponse =
        c.call("ExecuteMassEdit", ExecuteMassEditRequest { script: "invalid;".into() });
    assert!(!invalid.success);
    let target = rows.rows.iter().find(|r| r.id == 101).unwrap().index;
    let before = life(&c, target);
    // The request expires after the action ran but before publication.
    // Its changes and undo record must both disappear.
    w.host
        .edit_project(w.project(), |p| {
            let checks = std::cell::Cell::new(0);
            let result = ed_param::mass_edit_engine::apply_while(p, 0, "param Bullet: id 101: life: = 3;", || {
                checks.set(checks.get() + 1);
                checks.get() < 3
            });
            assert_eq!(result.unwrap_err().code, sb_contract::ErrorCode::Cancelled);
            assert!(p.undo(HISTORY)?.is_none());
            Ok(())
        })
        .unwrap();
    assert_eq!(life(&c, target), before);
    let result: ExecuteMassEditResponse =
        c.call("ExecuteMassEdit", ExecuteMassEditRequest { script: "param Bullet: id 101: life: = 3;".into() });
    assert!(result.success, "{}", result.result);
    assert_eq!(life(&c, target), "3");
    undo(&w);
    assert_eq!(life(&c, target), before);
    let response: ReloadParamsResponse =
        c.call("ReloadParams", ReloadParamsRequest { param_names: vec![param_name.clone()] });
    assert!(response.reloaded_params.is_empty());
    assert_eq!(response.failed_params, [param_name]);
    enable(&w, false);
}

#[test]
fn the_original_clients_parameter_requests_get_the_same_wire_replies() {
    use base64::{engine::general_purpose::STANDARD, Engine};

    let w = World::without_server(register);
    w.open();
    let c = client(&w);
    let fixture = include_str!("../fixtures/soapstone/wire.json");
    let calls: Vec<Value> = serde_json::from_str(fixture).unwrap();
    assert_eq!(calls.len(), 14);
    for (i, call) in calls.iter().enumerate() {
        let method = call["Method"].as_str().unwrap();
        let request = STANDARD.decode(call["Request"].as_str().unwrap()).unwrap();
        let expected = STANDARD.decode(call["Response"].as_str().unwrap()).unwrap();
        let (status, response) = c.send_bytes(method, &request, false);
        assert_eq!(status, "0", "request {i} {method}");
        let actual = &response[5..];
        if actual != expected {
            let at = actual.iter().zip(&expected).take_while(|(a, b)| a == b).count();
            let window =
                |v: &[u8]| String::from_utf8_lossy(&v[at.saturating_sub(14)..v.len().min(at + 38)]).into_owned();
            panic!("request {i} {method} at byte {at}, got {:?}, expected {:?}", window(actual), window(&expected));
        }
    }
    enable(&w, false);
}
