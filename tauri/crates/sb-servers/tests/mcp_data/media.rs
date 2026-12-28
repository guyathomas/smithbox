use super::super::support::{from_base64, Session};
use super::*;
use ed_sound::backend::{Decoder, SoundInfo, Source};
use sb_contract::Result;
use sb_render::capture::SnapshotPixels;
use std::{
    fs,
    io::{Cursor, Read},
    path::Path,
    sync::Arc,
};

/// The fixture FSB has made-up audio. The editor's decoder service lets
/// the test prove which sample is decoded, independently of vgmstream.
struct Sample;
impl Decoder for Sample {
    fn check(&self) -> Result<()> {
        Ok(())
    }
    fn info(&self, _: &Source) -> Result<SoundInfo> {
        Ok(SoundInfo::default())
    }
    fn decode(&self, source: &Source) -> Result<Box<dyn Read + Send>> {
        assert_eq!(source.extension, "fsb");
        assert_eq!(source.number, 1);
        assert_eq!(source.data.read()?.len(), 147);
        Ok(Box::new(Cursor::new(b"decoded first sample")))
    }
}

#[test]
fn fmod_index_events_and_export_share_the_sound_editor() {
    let world = World::with(|r| {
        ed_sound::register(r);
        r.service::<dyn Decoder>(Arc::new(Sample));
        data::register(r);
    });
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ed-sound/tests/fixtures/backend/sdt.json");
    let fixture: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    for (path, value) in fixture["Files"].as_object().unwrap() {
        let path = world.folder.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, from_base64(value.as_str().unwrap())).unwrap();
    }
    world.open();
    let s = world.session();
    let list = || s.value("list_sound_banks", json!({"filter":"main"}));
    let first = list();
    assert_eq!(first["middleware"], "Fmod");
    let main = |list: &Value| {
        list["banks"].as_array().unwrap().iter().find(|v| v["name"] == "main").unwrap()["sounds"].clone()
    };
    assert!(main(&first).is_null());
    let bank = s.value("get_sound_bank", json!({"bank":"sound\\main.fsb"}));
    let oracle = &fixture["Opened"]["/sound/main.fsb"];
    assert_eq!(bank["format"], oracle["FormatInfo"]);
    assert_eq!(main(&list()), oracle["Sounds"].as_array().unwrap().len());
    assert_eq!(bank["sounds"][0]["sound"], "s100");
    assert_eq!(bank["events"][0]["actions"], "1 layer");
    let matches = s.value("search_sounds", json!({"text":"100"}));
    assert_eq!(matches["count"], 1);
    assert_eq!(matches["matches"][0]["eventName"], "s000000100");
    assert_eq!(matches["matches"][0]["bankPath"], "/sound/main.fsb");
    let file = world.folder.0.join("out.wav");
    let mut args = json!({"bank":"main","sound":"0","path":file});
    world.set(json!({"Mcp_Allow_File_Access":false}));
    assert!(s.tool("export_sound", args.clone()).1);
    assert!(!file.exists());
    world.set(json!({"Mcp_Allow_File_Access":true}));
    args["format"] = "wem".into();
    assert!(s.tool("export_sound", args.clone()).1);
    args["format"] = "wav".into();
    assert_eq!(s.value("export_sound", args)["bytes"], 20);
    assert_eq!(fs::read(file).unwrap(), b"decoded first sample");
}

fn picture(s: &Session, tool: &str, args: Value) -> (Value, Vec<u8>) {
    let reply = s.request("tools/call", json!({"name":tool,"arguments":args}));
    let content = &reply["result"]["content"];
    assert_eq!(content[0]["mimeType"], "image/png", "{reply:?}");
    let picture = from_base64(content[0]["data"].as_str().unwrap());
    assert!(picture.starts_with(b"\x89PNG"));
    (serde_json::from_str(content[1]["text"].as_str().unwrap()).unwrap(), picture)
}

#[test]
fn texture_pixels_follow_replacement_undo_and_full_size_named_captures() {
    let world = World::with(|r| {
        ed_texture::register(r);
        data::register(r);
    });
    fs::copy(world.folder.0.join("game/chr/c3020.tpf"), world.folder.0.join("project/chr/c3020.tpf")).unwrap();
    world.open();
    let s = world.session();
    let file = "/chr/c3020.tpf";
    let target = json!({"file":file,"texture":"c3020"});
    let get = || s.value("get_texture_info", json!({"file":file}));
    let first = get();
    assert_eq!(first["textures"][0]["name"], "c3020");
    assert_eq!(first["textures"][0]["width"], 4);
    assert_eq!(s.value("render_texture", json!({"file":file}))["textures"][0]["size"], "4x4");
    let png = world.folder.0.join("images/view.png");
    let mut before = target.clone();
    before["saveTo"] = json!(png);
    before["name"] = "before".into();
    world.set(json!({"Mcp_Allow_File_Access":false,"Mcp_Allow_Edits":true}));
    assert!(s.tool("render_texture", before.clone()).1);
    assert!(!png.exists());
    world.set(json!({"Mcp_Allow_File_Access":true}));
    let (info, initial) = picture(&s, "render_texture", before);
    assert_eq!(fs::read(&png).unwrap(), initial);
    assert_eq!(info["sourceWidth"], 4);
    assert_eq!(info["info"]["texture"], "c3020");
    let source = world.folder.0.join("red.png");
    let red = SnapshotPixels { width: 8, height: 8, rgba: [255, 0, 0, 255].repeat(64) };
    fs::write(&source, red.png().unwrap()).unwrap();
    let mut replace = target.clone();
    replace["path"] = json!(source);
    replace["mips"] = "none".into();
    replace["matchSize"] = true.into();
    world.set(json!({"Mcp_Allow_Edits":false}));
    assert!(s.tool("replace_texture", replace.clone()).1);
    world.set(json!({"Mcp_Allow_Edits":true}));
    let changed = s.value("replace_texture", replace);
    assert_eq!(changed["after"]["width"], 4);
    assert_eq!(get()["modified"], true);
    let mut after = target.clone();
    after["name"] = "after".into();
    let (_, new) = picture(&s, "render_texture", after);
    assert_ne!(new, initial);
    let captures = s.value("list_captures", json!({}));
    assert_eq!(captures["captures"].as_array().unwrap().len(), 2);
    let (diff, _) = picture(&s, "compare_captures", json!({"a":" Before ","b":"after","threshold":8}));
    assert_eq!(diff["changedPixels"], 16);
    assert_eq!(diff["changedBounds"], json!({"x":0,"y":0,"width":4,"height":4}));
    let mut export = target.clone();
    export["path"] = json!(world.folder.0);
    export["format"] = "dds".into();
    let result = s.value("export_texture", export);
    assert!(fs::read(result["written"].as_str().unwrap()).unwrap().starts_with(b"DDS "));
    s.value("undo", json!({"editor":"textures"}));
    assert_eq!(get(), first);
    assert_eq!(picture(&s, "render_texture", target).1, initial);
}
