//! DS3 direct merges read loose project params but rebuild the game's Data0.bdt.
use super::*;
use ed_param::upgrader::Context;
use sb_containers::{decrypt_regulation, encrypt_regulation, read_file, write_file};
use serde_json::{json, Value as Json};

const GAME: &str = "game/Data0.bdt";
const LOOSE: &str = "param/gameparam/gameparam_dlc2.parambnd.dcx";
const OUTPUT: &str = "merged.bdt";

fn task(world: &World, action: &str, args: Json) -> Result<Json> {
    let call = Call { name: format!("param/merge/{action}"), project: Some(world.id), args };
    let id = serde_json::from_str(&world.host.call(call)?.into_json()?)?;
    Ok(serde_json::from_str(&world.host.shared.tasks().wait(id)?.into_json()?)?)
}

fn regulation(world: &World, path: &str) -> (Bnd4, DcxType) {
    decrypt_regulation(&bytes_of(world, path), Game::Ds3, &Default::default()).unwrap()
}

fn write_game(world: &World, binder: &Bnd4, compression: DcxType) {
    let bytes = encrypt_regulation(binder, compression, Game::Ds3, None).unwrap();
    fs::write(world.folder.join(GAME), bytes).unwrap();
}

fn member(binder: &Bnd4, name: &str) -> usize {
    binder.files.iter().position(|file| file.name.as_deref().unwrap().ends_with(name)).unwrap()
}

fn analyse() -> (World, Json) {
    let world = world_of("ds3_loose", |_| ());
    let project = world.folder.join("project").join(LOOSE);
    let other = world.folder.join("other").join(LOOSE);
    let (mut loose, codec) = read_file::<Bnd4>(&fs::read(&project).unwrap()).unwrap();
    let (mut game, compression) = regulation(&world, GAME);
    // The bank fixture uses 07D7R6. ParamRegulationAutoMerge requires a numeric version matching the loose bank.
    game.version.clone_from(&loose.version);
    write_game(&world, &game, compression);

    // Keep one ordinary param unchanged. Only the other project supplies the extra GameProgressParam row.
    let bullet = member(&loose, "BulletCreateLimitParam.param");
    let progress = member(&loose, "GameProgressParam.param");
    let extra = member(&loose, "other.bin");
    loose.files[bullet].bytes.clone_from(&game.files[member(&game, "BulletCreateLimitParam.param")].bytes);
    loose.files[extra].bytes = b"loose only".to_vec();
    fs::create_dir_all(other.parent().unwrap()).unwrap();
    fs::write(&other, write_file(&loose, codec).unwrap()).unwrap();
    loose.files[progress].bytes.clone_from(&game.files[member(&game, "GameProgressParam.param")].bytes);
    fs::write(&project, write_file(&loose, codec).unwrap()).unwrap();
    let source = Descriptor {
        project_guid: "other".into(),
        project_name: "Other".into(),
        project_type: ProjectType::DS3,
        project_path: world.folder.join("other").display().to_string(),
        data_path: world.folder.join("game").display().to_string(),
        enable_param_editor: true,
        ..Descriptor::default()
    };
    world.host.shared.update(|projects: &mut sb_core::app_host::Projects| projects.list.push(Arc::new(source)));
    world.load().unwrap();
    world.change("GameProgressParam");
    fs::write(world.folder.join(OUTPUT), b"previous export").unwrap();
    let args = json!({"kind":"Direct","sources":[{"kind":"Project","guid":"other"}],
        "includeProject":true,"autoUpgrade":false,"strategy":"StopOnConflict"});
    let id = task(&world, "analyse", args).unwrap();
    (world, id)
}

fn review(world: &World, id: &Json, name: &str) -> Result<Json> {
    task(world, "review-export", json!({"id":id,"name":world.folder.join(name),"regulation":true}))
}

fn export(world: &World, id: &Json, name: &str, ticket: &Json) -> Result<Json> {
    let args = json!({"id":id,"name":world.folder.join(name),"regulation":true,"overwrite":true,"review":ticket["id"]});
    task(world, "export", args)
}

#[test]
fn export_keeps_unedited_game_members_and_both_loose_sources() {
    let (world, id) = analyse();
    let mut before = world.files();
    let ticket = review(&world, &id, OUTPUT).unwrap();
    assert!(ticket["question"].is_string());
    export(&world, &id, OUTPUT, &ticket).unwrap();
    let (original, compression) = regulation(&world, GAME);
    let (mut merged, codec) = regulation(&world, OUTPUT);
    assert_eq!(codec, compression);
    let (other, _) = read_file::<Bnd4>(&bytes_of(&world, &format!("other/{LOOSE}"))).unwrap();
    let index = member(&original, "GameProgressParam.param");
    let bytes = &mut merged.files[index].bytes;
    world.read(|project, banks| {
        let context = Context::of(project).unwrap();
        let read = |data: &[u8]| context.read_param("GameProgressParam", data, banks.primary.version()).unwrap();
        let param = read(bytes);
        let source = read(&other.files[member(&other, "GameProgressParam.param")].bytes);
        let live = banks.primary.get("GameProgressParam").unwrap().param();
        let vanilla = banks.vanilla.get("GameProgressParam").unwrap().param();
        assert_eq!(param.rows().iter().map(|row| row.id).collect::<Vec<_>>(), [100, 100, 200, 300, 400, 500]);
        for (after, before) in [(0, 0), (1, 1), (5, 4)] {
            assert_eq!(param.row_data(after).unwrap(), vanilla.row_data(before).unwrap());
        }
        assert_eq!(param.row_data(2).unwrap(), live.row_data(2).unwrap());
        assert_ne!(param.row_data(2).unwrap(), vanilla.row_data(2).unwrap());
        assert!(!live.rows().iter().any(|row| row.id == 400));
        assert_eq!(param.row_data(4).unwrap(), source.row_data(4).unwrap());
    });
    // Apart from the merged param, preserve the complete game binder, including unknown and stay-param entries.
    bytes.clone_from(&original.files[index].bytes);
    assert_eq!(merged, original);
    before.insert(OUTPUT.into(), bytes_of(&world, OUTPUT));
    assert_eq!(world.files(), before);
    assert_eq!(world.unsaved(), ["GameProgressParam"]);
}

#[test]
fn a_changed_game_member_after_review_preserves_the_previous_export() {
    let (world, id) = analyse();
    let ticket = review(&world, &id, OUTPUT).unwrap();
    let (mut binder, compression) = regulation(&world, GAME);
    let stay = binder.files.iter_mut().find(|f| f.name.as_deref().unwrap().ends_with(".stayparam")).unwrap();
    stay.bytes[0] ^= 1;
    write_game(&world, &binder, compression);
    let before = world.files();
    assert_eq!(export(&world, &id, OUTPUT, &ticket).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(world.files(), before);
    assert_eq!(bytes_of(&world, OUTPUT), b"previous export");
}

#[test]
fn neither_loose_source_can_be_the_reviewed_output() {
    let (world, id) = analyse();
    let before = world.files();
    for folder in ["project", "other"] {
        let source = format!("{folder}/{LOOSE}");
        let ticket = review(&world, &id, OUTPUT).unwrap();
        assert!(ticket["question"].is_string());
        assert!(export(&world, &id, &source, &ticket).is_err());
        assert_eq!(review(&world, &id, &source).unwrap_err().code, ErrorCode::Invalid);
    }
    assert_eq!(world.files(), before);
}

#[test]
fn the_first_loose_save_is_a_project_source_without_reopening() {
    first_loose_save(false);
}

#[test]
fn a_first_loose_save_after_analysis_cannot_be_replaced_by_a_regulation() {
    first_loose_save(true);
}

fn first_loose_save(save_after_analysis: bool) {
    let world = world_of("ds3_first_loose", |_| ());
    let (mut game, compression) = regulation(&world, GAME);
    game.version = "13010000".into();
    write_game(&world, &game, compression);
    let other = world.folder.join("other.bdt");
    fs::copy(world.folder.join(GAME), &other).unwrap();
    world.load().unwrap();
    let source = format!("project/{LOOSE}");
    assert!(!world.folder.join(&source).exists());
    world.change("GameProgressParam");
    let save = || {
        assert!(world.save().failed.is_empty());
        assert!(world.unsaved().is_empty());
        assert!(world.folder.join(&source).is_file());
    };
    if !save_after_analysis {
        save();
    }

    // The open bank was loaded from Data0.bdt. Its own first save created the loose binder.
    let args = json!({"kind":"Direct","sources":[{"kind":"File","path":other}],
        "includeProject":true,"autoUpgrade":false,"strategy":"StopOnConflict"});
    let id = task(&world, "analyse", args).unwrap();
    if save_after_analysis {
        save();
    }
    let before = world.files();
    assert_eq!(review(&world, &id, OUTPUT).unwrap()["question"], Json::Null);
    assert_eq!(review(&world, &id, &source).unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(world.files(), before);
}
