//! What the viewer gets of a texture, small pictures for others, and images into and out of the editor.

mod common;

use std::path::Path;

use common::{binder, dds, project, tpf, World};
use ed_texture::transfer::{import_cells, CellRect, CellSource, SheetCells, SheetImage};
use sb_contract::services::thumbnails::{PictureOf, Thumbnails};
use sb_contract::*;
use sb_texture::{export as to_file, ExportFormat};
use serde_json::{json, Value as Json};

const PATH: &str = "/chr/c9990.texbnd.dcx";

fn world() -> World {
    let mut first = tpf(&["a", "b", "A?"]);
    first.textures[1].bytes = dds(64, 32, [9, 8, 7, 6]).into();
    let data = binder(&[("c9990", first), ("other", tpf(&["a"]))]);
    World::new(ProjectType::ER, &[("project/chr/c9990.texbnd.dcx".to_owned(), data)].into())
}

fn pixels(world: &World, args: Json) -> Result<([u32; 5], Vec<u8>)> {
    let Answer::Bytes(bytes) = world.answer("texture/image/pixels", args)? else { panic!("not bytes") };
    let (head, pixels) = bytes.split_at(20);
    let head: Vec<_> = head.chunks(4).map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap())).collect();
    Ok((head.try_into().unwrap(), pixels.to_vec()))
}

fn part(texture: u32, x: u32, y: u32, width: u32, height: u32) -> Json {
    json!({ "texture": texture, "level": null, "zoom": 1, "slice": 0, "x": x, "y": y, "width": width, "height": height })
}

#[test]
fn the_viewer_gets_parts_of_a_texture() {
    let world = world();
    world.open(PATH);
    let texture = world.tpf(PATH, 0).1[1];
    let info = world.get("texture/image/info", json!({ "texture": texture }));
    assert_eq!(info["levels"], json!([{ "width": 64, "height": 32, "slices": 1 }]));
    let (head, data) = pixels(&world, part(texture, 10, 4, 5, 3)).unwrap();
    assert_eq!((head, data), ([0, 10, 4, 5, 3], [9, 8, 7, 6].repeat(15)));
    // It ends with the texture
    let (head, data) = pixels(&world, part(texture, 60, 30, 100, 100)).unwrap();
    assert_eq!((head, data.len()), ([0, 60, 30, 4, 2], 32));
    let mut other = part(texture, 0, 0, 1, 1);
    other["slice"] = json!(1);
    assert!(pixels(&world, other).is_err());

    // An edit is seen at once
    let image = world.folder.join("images/new.dds");
    std::fs::write(&image, dds(16, 16, [1, 1, 1, 1])).unwrap();
    world.get("texture/import/replace", json!({ "view": 0, "texture": texture, "file": image }));
    assert_eq!(pixels(&world, part(texture, 0, 0, 1, 1)).unwrap().1, [1, 1, 1, 1]);
    world.undo();
    assert_eq!(pixels(&world, part(texture, 0, 0, 1, 1)).unwrap().1, [9, 8, 7, 6]);
}

#[test]
fn every_texture_of_the_games_can_be_shown() {
    for (game, path) in [("ds1r", "/map/m10/m10_0000.tpfbhd"), ("er", "/chr/c2010_h.texbnd.dcx")] {
        let world = project(game);
        world.open(path);
        let count = world.container(path).tpfs().count();
        for texture in (0..count).flat_map(|index| world.tpf(path, index).1) {
            let info = world.get("texture/image/info", json!({ "texture": texture }));
            for (level, size) in info["levels"].as_array().unwrap().iter().enumerate() {
                let mut args = part(texture, 0, 0, 64, 64);
                args["level"] = json!(level);
                let (head, data) = pixels(&world, args).unwrap();
                assert_eq!((json!(head[3]), json!(head[4])), (size["width"].clone(), size["height"].clone()));
                assert_eq!(data.len() as u32, head[3] * head[4] * 4);
            }
        }
    }
}

#[test]
fn an_import_tells_what_failed() {
    let world = world();
    world.open(PATH);
    let (tpf, textures) = world.tpf(PATH, 0);
    let images = world.folder.join("images");
    let image = |name: &str| images.join(name).display().to_string();
    std::fs::write(images.join("b.dds"), dds(8, 8, [1, 2, 3, 4])).unwrap();
    std::fs::write(images.join("broken.png"), [1, 2, 3]).unwrap();
    let files = json!([image("b.dds"), image("broken.png"), image("missing.png")]);
    let args = json!({ "view": 0, "tpf": tpf, "after": textures[1], "files": files });
    let report = world.get("texture/import/add", args);
    assert_eq!((&report["applied"], &report["files"]), (&json!(1), &json!(3)));
    let failed: Vec<_> = report["failed"].as_array().unwrap().iter().map(|line| line.as_str().unwrap()).collect();
    assert!(failed[0].starts_with("broken.png: ") && failed[1].starts_with("missing.png: "), "{failed:?}");
    assert_eq!(world.names(tpf), ["a", "b", "b_1", "A?"]);
    world.undo();
    assert_eq!(world.names(tpf), ["a", "b", "A?"]);

    let empty = world.folder.join("images/empty");
    std::fs::create_dir(&empty).unwrap();
    let report = world.get("texture/import/replace-folder", json!({ "view": 0, "tpf": tpf, "folder": empty }));
    assert_eq!(report["applied"], 0);
    assert!(report["message"].as_str().unwrap().contains("empty"));
    let missing = json!({ "view": 0, "tpf": tpf, "folder": world.folder.join("none") });
    assert!(world.call("texture/import/replace-folder", missing).is_err());
    assert!(world.unsaved().is_empty());
}

#[test]
fn images_come_into_cells_of_a_sheet() {
    let world = world();
    world.open(PATH);
    let textures = world.tpf(PATH, 0).1;
    let (small, sheet) = (textures[0], textures[1]);
    let file = world.folder.join("images/red.png");
    let red = to_file(&dds(4, 4, [255, 0, 0, 255]), ExportFormat::Png).unwrap();
    std::fs::write(&file, red).unwrap();
    let cell = |x, y, width, height| CellRect { x, y, width, height };
    let source = |name: &str, cell, image| CellSource { name: name.to_owned(), cell, image };
    let cells = |file: &Path| SheetCells {
        texture: sheet,
        cells: vec![
            source("red", cell(8, 8, 8, 8), SheetImage::File(file.to_owned())),
            source("part", cell(0, 0, 4, 4), SheetImage::Sheet { texture: small, part: cell(0, 0, 4, 4) }),
        ],
        grow: Some((128, 64)),
    };
    let import = |sheets, all| {
        import_cells(&world.cx(), 0, Description::new("Cells"), sheets, all, |_, applied| {
            assert_eq!(applied, [sheet]);
            Ok(Vec::new())
        })
    };
    let report = import(vec![cells(&file)], true).unwrap();
    assert_eq!((report.applied, report.failed.len()), (1, 0), "{report:?}");
    let pixel = |x, y| pixels(&world, part(sheet, x, y, 1, 1)).unwrap().1;
    assert_eq!(pixel(10, 10), [255, 0, 0, 255]);
    assert_eq!(pixel(1, 1), [0, 2, 3, 255]);
    assert_eq!((pixel(20, 20), pixel(63, 31)), (vec![9, 8, 7, 6], vec![9, 8, 7, 6]));
    let info = world.get("texture/image/info", json!({ "texture": sheet }));
    assert_eq!((&info["levels"][0]["width"], &info["levels"][0]["height"]), (&json!(128), &json!(64)));
    world.undo();
    assert_eq!(pixel(10, 10), [9, 8, 7, 6]);

    let failed = import(vec![cells(Path::new("missing.png"))], true).unwrap();
    assert_eq!((failed.applied, failed.failed.len()), (0, 1));
    assert!(world.unsaved().is_empty());
}

#[test]
fn textures_and_tpfs_are_exported() {
    let world = world();
    let doc = world.open(PATH);
    let (tpf, textures) = world.tpf(PATH, 0);
    let folder = world.folder.join("images");
    let export = |what: Json| {
        world.call("texture/export", json!({ "what": what, "folder": folder, "format": 0 })).map(|report| {
            let files = report["files"].as_array().unwrap().iter();
            let name =
                |file: &Json| Path::new(file.as_str().unwrap()).strip_prefix(&folder).unwrap().display().to_string();
            (files.map(name).collect::<Vec<_>>(), report["exists"].as_str().is_some())
        })
    };
    let files = export(json!({ "kind": "TpfTextures", "tpf": tpf })).unwrap().0;
    assert_eq!(files.len(), 3);
    assert_eq!(files[..2], ["a.dds", "b.dds"]);
    assert!(!files[2].contains('?'));
    assert_eq!(std::fs::read(folder.join("b.dds")).unwrap(), dds(64, 32, [9, 8, 7, 6]));
    assert_eq!(export(json!({ "kind": "ContainerTextures", "doc": doc })).unwrap().0.len(), 4);
    let files = export(json!({ "kind": "ContainerTpfs", "doc": doc })).unwrap().0;
    assert_eq!(files, ["c9990.tpf", "other.tpf"]);

    // The tool asks before it writes over a file
    world.settings(|settings| settings.texture_viewer.TextureViewerToolbar_ExportTexture_IncludeFolder = true);
    let viewed = |overwrite| json!({ "kind": "Viewed", "texture": textures[0], "overwrite": overwrite });
    let file = Path::new("c9990").join("a.dds").display().to_string();
    assert_eq!(export(viewed(false)).unwrap(), (vec![file.clone()], false));
    assert_eq!(export(viewed(false)).unwrap(), (vec![], true));
    assert_eq!(export(viewed(true)).unwrap(), (vec![file], false));
    let none = json!({ "what": viewed(true), "folder": world.folder.join("none"), "format": null });
    assert!(world.call("texture/export", none).is_err());
}

#[test]
fn others_get_small_pictures() {
    let world = world();
    let service = &world.host.shared.services::<dyn Thumbnails>()[0];
    let picture = |path: &str, name: Option<&str>, size| {
        let subject = PictureOf::Texture { path: path.to_owned(), name: name.map(str::to_owned) };
        service.picture(&world.cx(), &subject, size).map(|picture| {
            let picture = picture.unwrap();
            (picture.width, picture.height, picture.rgba[..4].to_vec())
        })
    };
    // The container isn't open
    assert_eq!(picture(PATH, Some("B"), 16).unwrap(), (16, 8, vec![9, 8, 7, 6]));
    assert_eq!(picture(PATH, None, 16).unwrap(), (8, 4, vec![0, 2, 3, 255]));
    assert!(picture(PATH, Some("missing"), 16).is_err());
    assert!(picture("/chr/c1.texbnd.dcx", None, 16).is_err());
    let icon = PictureOf::Icon { group: "Item".to_owned(), prefixes: Vec::new(), id: 1 };
    assert!(service.picture(&world.cx(), &icon, 16).unwrap().is_none());

    // What isn't saved is shown, but only while it is there
    world.open(PATH);
    let texture = world.tpf(PATH, 0).1[1];
    world.set(texture, "Name", "other").unwrap();
    assert!(picture(PATH, Some("b"), 16).is_err());
    assert_eq!(picture(PATH, Some("other"), 16).unwrap().0, 16);
}
