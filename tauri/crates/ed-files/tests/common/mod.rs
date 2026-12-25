//! A project of Armored Core VI, whose archives aren't encrypted, in a folder of its own that goes away with it.
#![allow(dead_code, reason = "each test program uses other parts")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_files::editor::FileEditor;
use sb_assets::tpf::{Platform, Texture};
use sb_assets::Tpf;
use sb_containers::bhd5::{self, FileHeader};
use sb_containers::{write_file, Bhd5, BhdDictionary, BinderFile, Bnd4, Bxf4, DcxType};
use sb_contract::*;
use sb_core::app_host::testing::ScriptedPlatform;
use sb_io::SoulsFile;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::Settings;
use serde_json::{json, Value as Json};

pub const CHARACTER: &str = "/chr/c0000.chrbnd.dcx";
pub const LAYOUT: &str = "/menu/hi/00_solo.tpfbhd";
pub const MENU: &str = "/menu/01_000_fe.gfx";
pub const SOUND: &str = "/1000051991.wem";
pub const TPF: &str = "/menu/hi/mine.tpf";
pub const SCRIPT: &str = "/script/notes/mine.lua";

/// An uncompressed DDS of one colour, with one level.
fn dds(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    let mut data = b"DDS ".to_vec();
    let mut put = |numbers: &[u32]| numbers.iter().for_each(|number| data.extend(number.to_le_bytes()));
    put(&[124, 0x100F, height, width, width * 4, 0, 1]);
    put(&[0; 11]);
    put(&[32, 0x41, 0, 32, 0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000]);
    put(&[0x1000, 0, 0, 0, 0]);
    data.extend(color.repeat((width * height) as usize));
    data
}

pub fn tpf(names: &[&str]) -> Vec<u8> {
    let texture = |(index, name): (usize, &&str)| Texture {
        name: (*name).to_owned(),
        platform: Platform::Pc,
        format: 9,
        mipmaps: 1,
        bytes: dds(8, 4, [index as u8 * 90 + 40, 120, 200, 255]).into(),
        ..Texture::default()
    };
    let textures = names.iter().enumerate().map(texture).collect();
    Tpf { platform: Platform::Pc, encoding: 1, flag2: 3, textures, ..Tpf::default() }.to_bytes().unwrap()
}

fn entries(files: &[(&str, Vec<u8>)]) -> Vec<BinderFile> {
    let file = |((name, bytes), id): (&(&str, Vec<u8>), i32)| BinderFile {
        id,
        name: Some(format!(r"N:\FNR\{name}")),
        bytes: bytes.clone(),
        ..BinderFile::default()
    };
    files.iter().zip(0..).map(file).collect()
}

pub fn binder(files: &[(&str, Vec<u8>)], compression: DcxType) -> Vec<u8> {
    let binder = Bnd4 { version: "17B12F43".to_owned(), unicode: true, files: entries(files), ..Bnd4::default() };
    write_file(&binder, compression).unwrap()
}

/// Two entries have the same name, one is a binder, and one says that it is but isn't.
pub fn character() -> Vec<u8> {
    let inner = [("chr\\a000_000000.hkx", b"first".to_vec()), ("chr\\a000_000001.hkx", b"second".to_vec())];
    let files = [
        ("C0000.flver", b"FLVER\0 not really".to_vec()),
        ("c0000.tpf", tpf(&["c0000_a", "c0000_n"])),
        ("c0000_a00.anibnd", binder(&inner, DcxType::None)),
        ("bad.anibnd", b"BND4".to_vec()),
        ("readme.txt", b"\xEF\xBB\xBFHello\r\nthere".to_vec()),
        ("readme.txt", b"again".to_vec()),
    ];
    binder(&files, DcxType::DcxDflt10000_24_9)
}

/// The files of the game's archive, by path.
fn archived() -> Vec<(&'static str, Vec<u8>)> {
    vec![(CHARACTER, character()), (SOUND, (0..40).collect()), (MENU, b"GFX of the game".to_vec())]
}

fn archive(files: &[(&str, Vec<u8>)]) -> [Vec<u8>; 2] {
    let (mut headers, mut data) = (Vec::new(), b"BDF4".to_vec());
    for (path, contents) in files {
        // In the archives of the game the files are padded
        let padded = contents.len().next_multiple_of(16);
        headers.push(FileHeader {
            file_name_hash: BhdDictionary::compute_hash(path, bhd5::Game::EldenRing),
            padded_file_size: padded as i32,
            unpadded_file_size: contents.len() as i64,
            file_offset: data.len() as i64,
            sha_hash: None,
            aes_key: None,
        });
        data.extend(contents);
        data.resize(data.len() + padded - contents.len(), 0);
    }
    let mut bhd = Bhd5::new(bhd5::Game::EldenRing);
    bhd.buckets = vec![headers];
    [bhd.write().unwrap(), data]
}

/// In the folders `game` and `project`.
pub fn files() -> Vec<(String, Vec<u8>)> {
    let [bhd, bdt] = archive(&archived());
    let split = entries(&[(r"solo\one.tpf", tpf(&["one"])), (r"solo\two.tpf", tpf(&["two", "two_n"]))]);
    let (header, data) = Bxf4 { version: "17B12F43".to_owned(), files: split, ..Bxf4::default() }.write().unwrap();
    vec![
        ("game/Data0.bhd".to_owned(), bhd),
        ("game/Data0.bdt".to_owned(), bdt),
        (format!("game{LAYOUT}"), header),
        (format!("game{}", LAYOUT.replace("bhd", "bdt")), data),
        (format!("project{MENU}"), b"GFX of the mod".to_vec()),
        (format!("project{TPF}"), tpf(&["mine", "mine.v2"])),
        (format!("project{SCRIPT}"), b"-- a script\nlocal x = 1\n".to_vec()),
        ("project/.smithbox/hidden.txt".to_owned(), b"x".to_vec()),
    ]
}

pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
    pub platform: Arc<ScriptedPlatform>,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

pub fn put(folder: &Path, path: &str, data: &[u8]) {
    fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
    fs::write(folder.join(path), data).unwrap();
}

impl World {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("ed-files-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for (path, data) in files() {
            put(&folder, &path, &data);
        }
        let platform = Arc::new(ScriptedPlatform::default());
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_core::register(&mut registry);
        ed_files::register(&mut registry);
        registry.service::<dyn services::platform::Platform>(platform.clone());
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        host.shared.update::<Settings, _>(|settings| {
            settings.file_browser.ExtractDirectory = folder.join("out").display().to_string();
            settings.file_browser.UnpackDirectory = folder.join("unpacked").display().to_string();
        });
        let descriptor = Descriptor {
            project_type: ProjectType::AC6,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_file_browser: true,
            ..Descriptor::default()
        };
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok::<_, AppError>(())
        };
        let id = host.add_project(fill).unwrap();
        FileEditor.load(&TaskContext::detached(&host, Some(id))).unwrap();
        Self { host, id, folder, platform }
    }

    /// The result of a command, a task too.
    pub fn call(&self, name: &str, args: Json) -> Result<Json> {
        let mut answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        let kind = self.host.registry().commands().find(|(command, _)| *command == name).unwrap().1;
        if kind == CommandKind::Task {
            answer = self.host.shared.tasks().wait(serde_json::from_str(&answer.into_json()?).unwrap())?;
        }
        Ok(match answer {
            Answer::Bytes(bytes) => json!(bytes),
            answer => serde_json::from_str(&answer.into_json()?).unwrap(),
        })
    }

    /// One that works.
    pub fn get(&self, name: &str, args: Json) -> Json {
        self.call(name, args).unwrap_or_else(|error| panic!("{name}: {error:?}"))
    }

    /// The message of one that doesn't.
    pub fn refused(&self, name: &str, args: Json) -> String {
        self.call(name, args).unwrap_err().message
    }

    pub fn list(&self, source: &str, args: Json) -> (Json, Vec<Json>) {
        let list = self.get("list/open", json!({ "source": source, "args": args }))["list"].clone();
        let window = self.get("list/window", json!({ "list": list, "first": 0, "count": 1000 }));
        (list, window["rows"].as_array().unwrap().clone())
    }

    /// The names of the rows with their depth, and `*` for a selected one.
    pub fn names(&self, source: &str, args: Json) -> Vec<String> {
        let name = |row: &Json| {
            let depth = row["depth"].as_u64().unwrap_or_default() as usize;
            let mark = if row["selected"] == true { "*" } else { "" };
            format!("{}{}{mark}", " ".repeat(depth), row["cells"][0].as_str().unwrap())
        };
        self.list(source, args).1.iter().map(name).collect()
    }

    pub fn row(&self, source: &str, args: Json, name: &str) -> (Json, Json) {
        let (list, rows) = self.list(source, args);
        let found = rows.iter().find(|row| row["cells"][0] == name || row["cells"][1] == name);
        (list, found.unwrap_or_else(|| panic!("no {name}: {rows:?}")).clone())
    }

    /// Clicks on a row of the first view, with a key for `Add` or `Toggle`.
    pub fn select(&self, source: &str, args: Json, name: &str, mode: &str) {
        let (list, row) = self.row(source, args, name);
        self.get("list/select", json!({ "list": list, "rows": { "kind": "One", "id": row["id"] }, "mode": mode }));
    }

    pub fn state(&self) -> Json {
        self.get("file/view/state", json!({ "view": 0 }))
    }

    /// Shows a file in the first view and reads it.
    pub fn go(&self, path: &str) -> Json {
        assert_eq!(self.get("file/view/go", json!({ "view": 0, "path": path, "key": null })), true, "{path}");
        self.get("file/view/read", json!({ "view": 0 }));
        self.state()
    }

    /// The files in a folder beside those of the game and the project, by path.
    pub fn tree(&self, name: &str) -> Vec<(String, usize)> {
        let (root, mut found) = (self.folder.join(name), Vec::new());
        let mut folders = vec![root.clone()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).into_iter().flatten() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let name = path.strip_prefix(&root).unwrap().to_str().unwrap().replace('\\', "/");
                    found.push((name, fs::metadata(&path).unwrap().len() as usize));
                }
            }
        }
        found.sort();
        found
    }
}
