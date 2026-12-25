//! The scans of models and textures when something goes wrong, what they keep, and the small pictures of textures.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;

use common::{fixture, project, World};
use parking_lot::Mutex;
use sb_assets::tpf::{DxgiFormat, Platform, Texture as TpfTexture};
use sb_assets::Tpf;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4, Bxf4, DcxType};
use sb_contract::task::TaskState;
use sb_contract::*;
use sb_io::SoulsFile;
use sb_texture::dds::{HeaderStyle, Texture};
use sb_texture::{compress, decode_image_file, Image};
use serde_json::{json, Value as Json};

const TEXTURES: &str = "project/.smithbox/Project/Material/Textures.json";
const USAGE: &str = "project/.smithbox/Project/Material/Usage.json";
const RGBA8: DxgiFormat = DxgiFormat(28);
const RGBA8_SRGB: DxgiFormat = DxgiFormat(29);
const BC1: DxgiFormat = DxgiFormat(71);

fn error<T: std::fmt::Debug>(result: Result<T>) -> AppError {
    result.unwrap_err()
}

/// Calls `run` once, in the thread of the task, when a task of this command has begun its work.
fn when_running(world: &World, command: &'static str, run: impl FnOnce(TaskId) + Send + 'static) {
    let run = Mutex::new(Some(run));
    let sink = move |event: &Event| {
        let Event::Task(info) = event else { return };
        if info.command == command && info.state == TaskState::Running && !info.title.is_empty() {
            let run = run.lock().take();
            if let Some(run) = run {
                run(info.id);
            }
        }
    };
    world.host.subscribe(Arc::new(sink));
}

#[test]
fn a_scan_that_was_stopped_leaves_everything() {
    for (command, state, file) in
        [("material/usage/scan", "material/usage", USAGE), ("material/textures/scan", "material/textures", TEXTURES)]
    {
        let world = project("er");
        let host = Arc::downgrade(&world.host);
        when_running(&world, command, move |task| {
            host.upgrade().unwrap().shared.tasks().cancel(task).unwrap();
        });
        assert_eq!(error(world.call(command, json!(null))).code, ErrorCode::Cancelled);
        assert_eq!(world.get(state, json!(null))["scannedAt"], Json::Null);
        assert!(!world.folder.join(file).exists());

        // The next one isn't in its way
        let (host, id) = (Arc::downgrade(&world.host), world.id);
        let second = Arc::new(Mutex::new(None));
        let result = second.clone();
        when_running(&world, command, move |_| {
            let host = host.upgrade().unwrap();
            let call = Call { name: command.to_owned(), project: Some(id), args: json!(null) };
            let task = serde_json::from_str(&host.call(call).unwrap().into_json().unwrap()).unwrap();
            *result.lock() = Some(host.shared.tasks().wait(task).map(drop));
        });
        assert_ne!(world.get(command, json!(null))["scannedAt"], Json::Null);
        let second = second.lock().take().unwrap();
        assert_eq!(error(second).code, ErrorCode::Conflict, "one at a time");
        assert!(world.folder.join(file).exists());
    }
}

#[test]
fn a_scan_ends_with_its_project() {
    for command in ["material/usage/scan", "material/textures/scan"] {
        let world = project("er");
        let (host, id) = (Arc::downgrade(&world.host), world.id);
        when_running(&world, command, move |_| {
            host.upgrade().unwrap().close_project(id, |_| Ok(())).unwrap();
        });
        assert!(world.call(command, json!(null)).is_err());
        assert!(!world.folder.join("project/.smithbox/Project/Material").exists());
    }
}

#[test]
fn a_scan_tells_the_views_and_what_it_does() {
    let world = project("er");
    world.get("material/view/open", json!(null));
    world.events();
    for command in ["material/usage/scan", "material/textures/scan"] {
        world.get(command, json!(null));
        let events = world.events();
        let views: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::ViewChanged(changed) => Some(changed.view),
                _ => None,
            })
            .collect();
        assert_eq!(views, [0, 1], "{command}");
        let progress = events.iter().any(|event| matches!(event, Event::Task(info) if info.progress.is_some()));
        assert!(progress, "{command}");
    }
}

/// The projects and games of users have such files.
#[test]
fn damaged_files_do_not_stop_a_scan() {
    let case = fixture("project_er.json");
    let mut files = common::files_of(&case);
    let world = World::new(ProjectType::ER, &files);
    let whole = [
        world.get("material/usage/scan", json!(null))["flvers"].as_u64().unwrap(),
        world.get("material/textures/scan", json!(null))["names"].as_u64().unwrap(),
    ];
    drop(world);
    for name in ["project/chr/c1000.chrbnd.dcx", "project/chr/c1000.texbnd.dcx", "project/map/m10/m10_0000.tpfbhd"] {
        let data = &files[name];
        let half = data[..data.len() / 2].to_vec();
        files.insert(name.to_owned(), half);
    }
    let world = World::new(ProjectType::ER, &files);
    let flvers = world.get("material/usage/scan", json!(null))["flvers"].as_u64().unwrap();
    let names = world.get("material/textures/scan", json!(null))["names"].as_u64().unwrap();
    assert!(0 < flvers && flvers < whole[0], "{flvers} of {}", whole[0]);
    assert!(0 < names && names < whole[1], "{names} of {}", whole[1]);
}

#[test]
fn a_scan_is_kept_for_the_next_time() {
    let mut files = common::files_of(&fixture("project_er.json"));
    let text = |name: &str| fs::read_to_string(format!("{}/tests/fixtures/core/{name}", env!("CARGO_MANIFEST_DIR")));
    files.insert(USAGE.to_owned(), text("Usage.json").unwrap().into_bytes());
    files.insert(TEXTURES.to_owned(), text("Textures.json").unwrap().into_bytes());
    let world = World::new(ProjectType::ER, &files);

    // The files of the project were written just now, and these scans are from the past
    let expected =
        json!({ "scannedAt": "2026-01-02T03:04:05.1234567Z", "isStale": true, "containers": 3, "flvers": 2 });
    assert_eq!(world.get("material/usage", json!(null)), expected);
    let expected = json!({ "scannedAt": "2026-01-02T03:04:05Z", "isStale": true, "names": 3 });
    assert_eq!(world.get("material/textures", json!(null)), expected);
    let used = world.get("material/usage/of", json!({ "name": "b" }));
    let expected = json!([
        { "container": "/chr/c1000.chrbnd.dcx", "containerName": "c1000", "kind": "Character", "flver": "c1000.flver" }
    ]);
    assert_eq!(used, expected);
    let model = world.get("material/usage/model", json!({ "name": "C1000" }));
    assert_eq!(model, json!({ "kind": "Character", "materials": ["a<b>'é", "B"] }));
    assert_eq!(world.get("material/usage/model", json!({ "name": "c9999" })), Json::Null);
    let found = world.get("material/textures/find", json!({ "name": r"N:\tex\A+B.tif" }));
    assert_eq!(found["containers"], json!(["/chr/c1000.texbnd.dcx", "/parts/日本.tpf"]));
    assert_eq!(found["link"], "texture/view/c1000/A+B");

    // A new scan is up to date, also after loading again
    for command in ["material/usage/scan", "material/textures/scan"] {
        assert_eq!(world.get(command, json!(null))["isStale"], false);
    }
    let states = || ["material/usage", "material/textures"].map(|state| world.get(state, json!(null)));
    let before = states();
    world.load().unwrap();
    assert_eq!(states(), before);
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    for name in ["chr/c1000.chrbnd.dcx", "parts/common_body.tpf.dcx"] {
        let file = fs::File::options().write(true).open(world.folder.join("project").join(name)).unwrap();
        file.set_modified(later).unwrap();
    }
    world.load().unwrap();
    assert!(states().iter().all(|state| state["isStale"] == true));

    // What can't be read is as if there were none
    for broken in ["", "{", "[]", r#"{"ScannedAt":"yesterday"}"#, r#"{"Uses":{}}"#] {
        world.put(USAGE, broken.as_bytes());
        world.put(TEXTURES, broken.as_bytes());
        world.load().unwrap();
        assert!(states().iter().all(|state| state["scannedAt"].is_null()), "{broken}");
    }
}

#[test]
fn texture_names_are_searched_in_parts() {
    let world = project("er");
    let search = |text: &str, start: usize, count: usize| {
        let found = world.get("material/textures/search", json!({ "text": text, "start": start, "count": count }));
        let names = found["names"].as_array().unwrap().iter().map(|of| of["name"].as_str().unwrap().to_owned());
        (found["total"].as_u64().unwrap() as usize, names.collect::<Vec<_>>())
    };
    assert_eq!(search("", 0, 10), (0, vec![]), "nothing before a scan");
    world.get("material/textures/scan", json!(null));
    let (total, all) = search(" ", 0, 1000);
    assert!(total == all.len() && total > 3, "{all:?}");
    assert_eq!(search("", 1, 2), (total, all[1..3].to_vec()));
    assert_eq!(search("", total, 5), (total, vec![]));
    let part = all[0][1..].to_uppercase();
    let (_, found) = search(&format!(" {part} "), 0, 1000);
    assert_eq!(found, all.iter().filter(|name| name.to_uppercase().contains(&part)).cloned().collect::<Vec<_>>());
}

/// A texture of one colour in each of its mip levels.
fn dds(format: DxgiFormat, width: usize, height: usize, colors: &[[u8; 4]]) -> Vec<u8> {
    let level = |(level, color): (usize, &[u8; 4])| {
        let (width, height) = ((width >> level).max(1), (height >> level).max(1));
        let image = Image::rgba8(width, height, color.repeat(width * height)).unwrap();
        match format {
            BC1 => compress(&image, BC1).unwrap(),
            _ => image.reinterpret(format).unwrap(),
        }
    };
    let texture = Texture::from_levels(colors.iter().enumerate().map(level).collect()).unwrap();
    texture.write_dds(HeaderStyle::Dx10).unwrap()
}

fn tpf(textures: &[(&str, &[u8])]) -> Vec<u8> {
    let texture = |(name, dds): &(&str, &[u8])| TpfTexture {
        name: (*name).to_owned(),
        platform: Platform::Pc,
        bytes: (*dds).into(),
        ..TpfTexture::default()
    };
    Tpf { textures: textures.iter().map(texture).collect(), ..Tpf::default() }.to_bytes().unwrap()
}

fn packed(data: &[u8]) -> Vec<u8> {
    sb_containers::compress(data, DcxType::DcxDflt10000_44_9).unwrap()
}

fn file(name: &str, bytes: Vec<u8>) -> BinderFile {
    BinderFile::new(FileFlags::FLAG1, 0, Some(name.to_owned()), bytes)
}

/// A project whose index has these containers with these textures.
fn world_with(files: &[(&str, Vec<u8>)], names: Json) -> World {
    let containers: Vec<_> = files.iter().map(|(path, _)| *path).collect();
    let index = json!({ "ScannedAt": "2026-01-02T03:04:05Z", "Containers": containers, "Names": names });
    let mut all = BTreeMap::from([(TEXTURES.to_owned(), index.to_string().into_bytes())]);
    all.extend(files.iter().map(|(path, data)| (format!("project{path}"), data.clone())));
    World::new(ProjectType::ER, &all)
}

/// The size of the texture, that of the picture, and the colour of its first pixel.
type Picture = ((u32, u32), (usize, usize), [u8; 4]);

fn preview(world: &World, name: &str, size: u32, reload: bool) -> Result<Picture> {
    let args = json!({ "name": name, "size": size, "reload": reload });
    let data = world.answer("material/textures/preview", args)?.into_bytes()?;
    let number = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let image = decode_image_file(&data[8..]).unwrap();
    let color = image.pixels()[..4].try_into().unwrap();
    assert!(image.pixels().chunks(4).all(|pixel| pixel == color), "it has one colour");
    Ok(((number(0), number(4)), (image.width(), image.height()), color))
}

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const GREY: [u8; 4] = [100, 150, 200, 128];

#[test]
fn a_picture_is_small_and_has_the_colours_of_the_texture() {
    let texture = dds(BC1, 256, 128, &[RED, GREEN, BLUE]);
    let small = dds(RGBA8_SRGB, 8, 20, &[GREY]);
    let odd = dds(RGBA8, 300, 7, &[GREY]);
    let data = packed(&tpf(&[("other", &small), ("Large_A", &texture), ("small", &small), ("odd", &odd)]));
    let world = world_with(&[("/parts/a.tpf.dcx", data)], json!({ "large_a": [0], "small": [0], "odd": [0] }));
    // From the mip level that has this size or is the next larger one
    let large = |size| preview(&world, r"N:\GR\data\tex\large_a.tif", size, false).unwrap();
    assert_eq!(large(512), ((256, 128), (256, 128), RED), "it isn't enlarged");
    assert_eq!(large(128), ((256, 128), (128, 64), GREEN));
    assert_eq!(large(100), ((256, 128), (100, 50), GREEN));
    assert_eq!(large(64), ((256, 128), (64, 32), BLUE));
    assert_eq!(large(20), ((256, 128), (20, 10), BLUE));
    assert_eq!(large(1), ((256, 128), (16, 8), BLUE), "but not too small");
    assert_eq!(preview(&world, "small", 64, false).unwrap(), ((8, 20), (8, 20), GREY));
    assert_eq!(preview(&world, "odd", 64, false).unwrap(), ((300, 7), (64, 1), GREY));
}

#[test]
fn a_picture_has_a_largest_size() {
    let data = tpf(&[("wide", &dds(RGBA8, 2000, 4, &[RED]))]);
    let world = world_with(&[("/parts/a.tpf", data)], json!({ "wide": [0] }));
    assert_eq!(preview(&world, "wide", 5000, false).unwrap(), ((2000, 4), (1024, 2), RED));
}

#[test]
fn a_texture_is_found_in_every_kind_of_container() {
    let texture = |color| dds(RGBA8, 4, 4, &[color]);
    let binder = |files: Vec<BinderFile>| packed(&Bnd4 { files, ..Bnd4::default() }.to_bytes().unwrap());
    let inner = binder(vec![file("inner.tpf", tpf(&[("c", &texture(BLUE))]))]);
    let bnd = binder(vec![
        file("readme.txt", b"TPF".to_vec()),
        file("broken.tpf", b"TPF".to_vec()),
        file("a.tpf.dcx", packed(&tpf(&[("a", &texture(RED))]))),
        file("b.tpf", tpf(&[("b", &texture(GREEN))])),
        file("inner.commonbnd.dcx", inner),
    ]);
    let files = vec![file("d.tpf.dcx", packed(&tpf(&[("D", &texture(GREY))])))];
    let (bhd, bdt) = Bxf4 { files, ..Bxf4::default() }.write().unwrap();
    let files = [("/chr/a.texbnd.dcx", bnd), ("/map/m10/m10_0000.tpfbhd", bhd), ("/map/m10/m10_0000.tpfbdt", bdt)];
    // The first container is said to have the last one too, and there is none for `e`
    let world = world_with(&files, json!({ "a": [0], "b": [1, 0], "c": [0], "d": [0, 1], "e": [0, 1] }));
    for (name, color) in [("a", RED), ("b", GREEN), ("c", BLUE), ("d", GREY)] {
        assert_eq!(preview(&world, name, 32, false).unwrap(), ((4, 4), (4, 4), color), "{name}");
    }
    let failed = error(preview(&world, "e", 32, false));
    assert_eq!((failed.code, &*failed.message), (ErrorCode::NotFound, "Couldn't load e for the texture preview."));
    let unknown = error(preview(&world, "f", 32, false));
    assert_eq!(unknown.code, ErrorCode::NotFound);
    assert_ne!(unknown.message, failed.message);
}

#[test]
fn a_picture_is_made_once_until_it_is_asked_for_again() {
    let path = "/parts/a.tpf";
    let names: Vec<_> = (0..60).map(|index| format!("t{index}")).collect();
    let all_of = |color| {
        let texture = dds(RGBA8, 4, 4, &[color]);
        let textures: Vec<_> = names.iter().map(|name| (&**name, &texture[..])).collect();
        tpf(&textures)
    };
    let index = names.iter().map(|name| (name.clone(), json!([0]))).collect();
    let world = world_with(&[(path, all_of(RED))], Json::Object(index));
    let color = |name: &str, reload| preview(&world, name, 32, reload).unwrap().2;
    let file = format!("project{path}");
    assert_eq!(color("t0", false), RED);
    world.put(&file, &all_of(GREEN));
    assert_eq!(color("T0", false), RED);
    assert_eq!(color("t0", true), GREEN);
    assert_eq!(preview(&world, "t0", 16, false).unwrap().2, GREEN, "each size is a picture of its own");

    // The one that wasn't used for the longest time goes when there are too many
    assert_eq!(color("t1", false), GREEN);
    world.put(&file, &all_of(BLUE));
    for name in &names[2..47] {
        assert_eq!(color(name, false), BLUE);
    }
    assert_eq!(color("t0", false), GREEN);
    assert_eq!(color("t47", false), BLUE);
    assert_eq!((color("t0", false), color("t1", false)), (GREEN, GREEN));
    assert_eq!(color("t48", false), BLUE);
    world.put(&file, &all_of(RED));
    assert_eq!((color("t0", false), color("t2", false)), (GREEN, RED));

    // So is a failure, as the interface asks again each time a texture is shown
    let cut = dds(RGBA8, 4, 4, &[GREY])[..150].to_vec();
    for broken in [&b"TPF"[..], &[], &tpf(&[("t50", &cut), ("t51", &cut[..148])])] {
        world.put(&file, broken);
        for name in ["t50", "t51"] {
            error(preview(&world, name, 32, true));
        }
        world.put(&file, &all_of(RED));
        for name in ["t50", "t51"] {
            error(preview(&world, name, 32, false));
            assert_eq!(color(name, true), RED);
        }
    }
    fs::remove_file(world.folder.join(&file)).unwrap();
    assert_eq!(error(preview(&world, "t50", 32, true)).code, ErrorCode::NotFound);
}

#[test]
fn a_texture_of_a_model_is_exported() {
    let texture = |color| dds(RGBA8, 8, 8, &[color]);
    let files = [
        ("/parts/a.tpf.dcx", packed(&tpf(&[("body", &texture(RED)), ("other", &texture(BLUE))]))),
        ("/chr/c1000.tpf.dcx", packed(&tpf(&[("body", &texture(GREEN))]))),
    ];
    let world = world_with(&files, json!({ "body": [0], "other": [0] }));
    world.settings(|settings| {
        settings.texture_viewer.TextureViewerToolbar_ExportTextureType = sb_settings::settings::TextureExportType::PNG;
    });
    let export = |name: &str, model: Option<&str>, overwrite: bool| {
        world.answer("material/textures/export", json!({ "name": name, "model": model, "overwrite": overwrite }))
    };
    let told =
        |answer: Result<Answer>| -> Json { serde_json::from_str(&answer.unwrap().into_json().unwrap()).unwrap() };
    let color = |file: &Json| -> [u8; 4] {
        let image = decode_image_file(&std::fs::read(file.as_str().unwrap()).unwrap()).unwrap();
        image.pixels()[..4].try_into().unwrap()
    };
    // The one beside the model comes before those of the scan
    let first = told(export(r"N:\tex\Body.tif", Some("/chr/c1000.chrbnd.dcx"), false));
    assert_eq!((&first["exists"], color(&first["file"])), (&Json::Null, GREEN));
    assert!(first["file"].as_str().unwrap().replace('\\', "/").ends_with("project/output/Body.png"));
    let again = told(export("Body", None, false));
    assert!(again["exists"].is_string() && color(&first["file"]) == GREEN, "nothing is written");
    let over = told(export("Body", None, true));
    assert_eq!((&over["exists"], color(&over["file"])), (&Json::Null, RED));
    assert_eq!(color(&told(export("other", Some("/chr/c1000.chrbnd.dcx"), false))["file"]), BLUE);
    assert_eq!(export("nothing", None, false).unwrap_err().code, ErrorCode::NotFound);
}
