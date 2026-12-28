use super::*;
use ed_param::edit_core::ParamViews;
use internal::{primary_key::Id, property_value::Value as Scalar};

fn resource(c: &Client, kind: EditorResourceType) -> EditorResource {
    let info: ServerInfoResponse = c.call("GetServerInfo", ServerInfoRequest {});
    info.resources.into_iter().find(|r| r.r#type() == kind).unwrap()
}

fn ask(names: &[&str]) -> Vec<RequestedProperty> {
    names.iter().map(|&key| RequestedProperty { key: key.into(), non_trivial_only: false }).collect()
}
fn matches(key: &str, value: Scalar) -> MultiPropertyCondition {
    MultiPropertyCondition {
        conditions: vec![PropertyCondition {
            r#type: PropertyComparisonType::Equal.into(),
            key: key.into(),
            value: Some(PropertyValue { value: Some(value) }),
        }],
    }
}
fn search(
    resource: &EditorResource,
    path: &str,
    names: &[&str],
    filter: Vec<MultiPropertyCondition>,
) -> SearchObjectsRequest {
    SearchObjectsRequest {
        resource: Some(resource.clone()),
        result_type: Some(PrimaryKeyType { file: path.into(), category: PrimaryKeyCategory::Entry.into() }),
        search: Some(PropertySearch { all_of_any_conditions: filter }),
        properties: ask(names),
        options: Some(SearchOptions { max_results: 100 }),
    }
}
fn key(file: &str, id: i32, index: i32) -> PrimaryKey {
    PrimaryKey { file: file.into(), id: Some(Id::IntId(id.into())), index, namespace: 0 }
}

#[test]
fn logical_param_and_fmg_keys_round_trip_in_request_order() {
    let w = World::without_server(register);
    w.open();
    let c = client(&w);
    let params = resource(&c, EditorResourceType::Param);
    assert_eq!(params.game(), FromSoftGame::Sekiro);
    assert!(params.project_json_path.ends_with("project.json"));
    let mut r = search(
        &params,
        "param/GameParam/{0}.param",
        &["ID", "Param", "life", "unknown"],
        vec![matches("Param", Scalar::StringValue("Bullet".into())), matches("ID", Scalar::S32Value(100))],
    );
    let rows: SearchObjectsResponse = c.call("SearchObjects", r.clone());
    assert!(rows.results.len() >= 2);
    let file = "param/GameParam/Bullet.param";
    for (i, row) in rows.results.iter().enumerate() {
        assert_eq!(row.key.as_ref(), Some(&key(file, 100, i as i32)));
        assert_eq!(row.properties.len(), 3);
        assert_eq!(row.properties[0].value.as_ref().unwrap().value, Some(Scalar::S32Value(100)));
    }
    r.options = Some(SearchOptions { max_results: 1 });
    let first: SearchObjectsResponse = c.call("SearchObjects", r.clone());
    assert_eq!(first.results.len(), 1);
    let batch: BatchGetObjectsResponse = c.call(
        "BatchGetObjects",
        BatchGetObjectsRequest {
            resource: r.resource.clone(),
            keys: vec![key(file, 100, 1), key(file, -99999, 0), key(file, 100, 0)],
            properties: r.properties.clone(),
        },
    );
    assert_eq!(batch.results, [rows.results[1].clone(), rows.results[0].clone()]);
    let _: OpenObjectResponse =
        c.call("OpenObject", OpenObjectRequest { resource: r.resource.clone(), key: Some(key(file, 100, 1)) });
    w.host
        .read_project(w.project(), |p| {
            let views = p.parts.get::<ParamViews>()?;
            let row = views.get(views.active())?.active_row().unwrap();
            let doc = p.parts.get::<ed_param::bank::ParamBanks>()?.primary.get("Bullet").unwrap();
            assert_eq!(row, doc.row_uid(doc.rows_with_id(100).nth(1).unwrap()));
            Ok(())
        })
        .unwrap();
    r.resource.as_mut().unwrap().game = FromSoftGame::EldenRing.into();
    let wrong: SearchObjectsResponse = c.call("SearchObjects", r);
    assert!(wrong.results.is_empty());

    let text = resource(&c, EditorResourceType::Fmg);
    assert_eq!(text.name, "English");
    let query = search(
        &text,
        "msg/{0}/{1}.fmg",
        &["FMG", "ID", "Text"],
        vec![matches("FMG", Scalar::StringValue("GoodsName".into())), matches("ID", Scalar::S32Value(100))],
    );
    let rows: SearchObjectsResponse = c.call("SearchObjects", query.clone());
    let first = &rows.results[0];
    assert_eq!(first.key.as_ref(), Some(&key("msg/English/GoodsName.fmg", 100, 0)));
    let entry: GetObjectResponse = c.call(
        "GetObject",
        GetObjectRequest { resource: query.resource.clone(), key: first.key.clone(), properties: query.properties },
    );
    assert_eq!(entry.result.as_ref(), Some(first));
    let _: OpenObjectResponse =
        c.call("OpenObject", OpenObjectRequest { resource: Some(text), key: first.key.clone() });
    // The user can ask for a non-primary language before its background load.
    let french = EditorResource { name: "French".into(), ..query.resource.unwrap() };
    let entry: GetObjectResponse = c.call(
        "GetObject",
        GetObjectRequest {
            resource: Some(french),
            key: Some(key("msg/French/GoodsName.fmg", 200, 0)),
            properties: ask(&["Text"]),
        },
    );
    let result = entry.result.unwrap();
    assert_eq!(result.properties[0].value.as_ref().unwrap().value, Some(Scalar::StringValue("autre bouclier".into())));
    enable(&w, false);
}

#[test]
fn map_load_selection_and_first_match_use_the_open_editor() {
    use ed_map::session::{MapSession, MapViews};
    use sb_contract::ProjectType;
    use sb_fields::{ObjectValue, Value as Field};
    use sb_maps::read::MapFile;
    const NAME: &str = "m10_00_00_00";
    const PART: &str = "AEG099_610_9000";
    let world = World::game(ProjectType::ER, |r| {
        ed_map::register(r);
        register(r);
    });
    let mut file = MapFile::new(ProjectType::ER).unwrap();
    let list = file.parts_mut();
    let kind = list.kinds().iter().position(|k| k.name == "Asset").unwrap();
    let mut object = ObjectValue::new(list.describe_kind(kind).unwrap());
    sb_fields::set(&mut object, "Name", Field::String(PART.into())).unwrap();
    sb_fields::set(&mut object, "ModelName", Field::String("AEG099_610".into())).unwrap();
    list.insert(0, &object).unwrap();
    file.rebuild_models(NAME);
    let folder = world.folder.0.join("game/map/mapstudio");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(format!("{NAME}.msb.dcx")), file.to_bytes().unwrap()).unwrap();
    world.open();
    let c = client(&world);
    let mut map = resource(&c, EditorResourceType::Project);
    map.r#type = EditorResourceType::Map.into();
    map.name = NAME.into();
    let _: OpenResourceResponse = c.call("OpenResource", OpenResourceRequest { resource: Some(map.clone()) });
    wait_until("map loaded", || {
        world.host.read_project(world.project(), |p| Ok(p.parts.get::<MapSession>()?.find(NAME).is_some())).unwrap()
    });
    assert_eq!(resource(&c, EditorResourceType::Map).name, NAME);
    let q = search(
        &map,
        "map/mapstudio/{0}.msb",
        &["Map", "Type", "Name", "Namespace", "ModelName"],
        vec![matches("Name", Scalar::StringValue(PART.into()))],
    );
    let matches: SearchObjectsResponse = c.call("SearchObjects", q.clone());
    assert_eq!(matches.results.len(), 1);
    let found = &matches.results[0];
    let key = found.key.clone().unwrap();
    assert_eq!(key.namespace(), KeyNamespace::MapPart);
    assert_eq!(key.file, format!("map/mapstudio/{NAME}.msb"));
    assert_eq!(key.id, Some(Id::StrId(PART.into())));
    let same: GetObjectResponse = c.call(
        "GetObject",
        GetObjectRequest { resource: Some(map.clone()), key: Some(key.clone()), properties: q.properties },
    );
    assert_eq!(same.result.as_ref(), Some(found));
    let _: OpenObjectResponse = c.call("OpenObject", OpenObjectRequest { resource: Some(map.clone()), key: Some(key) });
    let selected = || {
        world
            .host
            .read_project(world.project(), |p| {
                let views = p.parts.get::<MapViews>()?;
                let selected = views.get(views.active())?.objects();
                let maps = p.parts.get::<MapSession>()?;
                Ok(selected.iter().copied().any(|id| maps.map_of(id).is_ok_and(|m| m.name_of(id) == PART)))
            })
            .unwrap()
    };
    wait_until("selected asset", selected);
    let _: OpenSearchResponse = c.call(
        "OpenSearch",
        OpenSearchRequest {
            resource: q.resource,
            result_type: q.result_type,
            search: q.search,
            open_first_result: true,
        },
    );
    assert!(selected());
    enable(&world, false);
}
