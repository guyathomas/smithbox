use super::*;
use sb_assets::{mtd, Mtd};
use sb_containers::{binder::FileFlags, BinderFile, Bnd4, DcxType};
use sb_io::SoulsFile;
use sb_scripts::gparam::{Field, FieldValue, FieldValues, Gparam, GparamVersion, Param};
use std::fs;

fn graphics() -> World {
    let world = World::with(|r| {
        data::register(r);
        ed_gparam::register(r);
        ed_material::register(r);
    });
    let put = |path: &str, data: Vec<u8>| {
        let target = world.folder.0.join("game").join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, data).unwrap();
    };
    let mut g = Gparam::new(GparamVersion::V5);
    g.wide_strings = true;
    let row = |time_of_day, value| FieldValue { id: 3, time_of_day, value };
    g.params.push(Param {
        key: "Light".into(),
        name: "Light Set".into(),
        comments: vec![],
        fields: vec![
            Field::new("Gain", "Intensity", FieldValues::Float(vec![row(0., 1.25), row(6., 2.)])),
            Field::new("Cloud", "Cloud", FieldValues::Int(vec![])),
        ],
    });
    put("param/drawparam/m11_00_0000.gparam.dcx", g.to_bytes().unwrap());

    let entry = |id, name: &str, full| {
        let mut m = Mtd {
            shader_path: "default.spx".into(),
            description: String::new(),
            params: vec![mtd::Param { name: "Hue".into(), value: mtd::ParamValue::Float3([1., 0.5, 0.25]) }],
            textures: vec![mtd::Texture {
                r#type: "g_Diffuse".into(),
                extended: true,
                uv_number: 1,
                shader_data_index: 0,
                path: "stone.tif".into(),
                unk_floats: vec![],
            }],
        };
        if full {
            m.params.push(mtd::Param { name: "Lights".into(), value: mtd::ParamValue::Int(3) });
        }
        BinderFile::new(FileFlags::FLAG1, id, Some(format!(r"N:\game\{name}.mtd")), m.to_bytes().unwrap())
    };
    let binder = Bnd4 { files: vec![entry(0, "stone", false), entry(1, "gold", true)], ..Default::default() };
    put("mtd/allmaterialbnd.mtdbnd.dcx", sb_containers::write_file(&binder, DcxType::DcxDflt10000_44_9).unwrap());
    world.open();
    world
}

#[test]
fn gparam_targets_distinguish_times_and_undo_as_a_unit() {
    let w = graphics();
    let s = w.session();
    let file = "m11_00_0000.gparam.dcx";
    assert_eq!(s.value("list_gparams", json!({"filter":"m11_00_0000"}))["total"], 1);
    let see = || s.value("get_gparam", json!({"file":file,"group":"light set"}))["fields"].clone();
    let first = see();
    let select = json!({"file":file,"group":"light","field":"Intensity"});
    w.set(json!({"Mcp_Allow_Edits":false}));
    assert_eq!(s.value("select_gparam", select)["selected"], "m11_00_0000 / Light / Gain");
    let set = json!({"file":file,"values":{"Light.Gain#3":"2"},"operation":"multiply"});
    assert!(s.tool("set_gparam_values", set.clone()).1);
    w.set(json!({"Mcp_Allow_Edits":true}));
    assert!(s.tool("set_gparam_values", json!({"file":file,"values":{"Light.Gain":"1","Light.Missing":"0"}})).1);
    assert_eq!(see(), first);
    s.value("set_gparam_values", set);
    assert_eq!(see()[0]["values"], json!([{"id":3,"value":"2.5"},{"id":3,"timeOfDay":6.0,"value":"4"}]));
    s.value("undo", json!({"editor":"gparam"}));
    assert_eq!(see(), first);
    let mut move_id = json!({"file":file,"target":"Light.Gain#3","newTimeOfDay":6});
    assert!(s.tool("set_gparam_value_id", move_id.clone()).1);
    move_id["timeOfDay"] = 0.into();
    assert!(s.tool("set_gparam_value_id", move_id.clone()).1);
    move_id["newId"] = 10.into();
    assert_eq!(s.value("set_gparam_value_id", move_id)["fromId"], 3);
    assert_eq!(s.value("add_gparam_value", json!({"file":file,"field":"Light.Cloud","value":"7"}))["id"], 3);
    assert_eq!(s.value("delete_gparam_values", json!({"file":file,"target":"Light.Gain","timeOfDay":6}))["left"], 0);
    let vanilla = json!({"editor":"gparams","file":file});
    assert_eq!(s.value("compare_vanilla", vanilla.clone())["modified"], json!(["Light"]));
    assert_eq!(s.value("revert_to_vanilla", vanilla)["reverted"], true);
    assert_eq!(see(), first);
}

#[test]
fn materials_share_the_editor_checks_templates_and_history() {
    let w = graphics();
    let s = w.session();
    let material = json!({"name":"stone"});
    let see = || s.value("get_material", material.clone())["material"].clone();
    assert_eq!(s.value("list_materials", json!({"type":"mtd","shader":"DEFAULT"}))["total"], 2);
    assert_eq!(s.value("select_material", material.clone())["selected"], "stone");
    let first = see();
    let mut values = json!({"name":"stone","params":{"hue":"0.125"},"textures":{"missing":"stone.tif"}});
    assert!(s.tool("set_material_values", values.clone()).1);
    assert_eq!(first, see());
    values["textures"] = json!({"g_Diffuse":"gold.tif"});
    assert_eq!(s.value("set_material_values", values)["changed"], 2);
    assert_eq!(see()["params"][0]["value"], "0.125, 0.125, 0.125");
    s.value("undo", json!({"editor":"material"}));
    assert_eq!(first, see());
    assert_eq!(s.value("add_material_entries", material.clone())["params"], json!(["Lights"]));
    assert_eq!(
        s.value("remove_material_entries", json!({"name":"stone","entries":["Lights","Hue","g_Diffuse"]}))["samplers"],
        json!(["g_Diffuse"])
    );
    assert_eq!(see()["params"], json!([]));
    let vanilla = json!({"editor":"materials","file":"stone"});
    s.value("run_checks", vanilla.clone());
    assert_eq!(s.value("compare_vanilla", vanilla.clone())["status"], "modified");
    assert_eq!(s.value("revert_to_vanilla", vanilla)["reverted"], true);
    assert_eq!(first, see());
}
