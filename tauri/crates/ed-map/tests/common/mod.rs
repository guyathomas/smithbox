//! A project with maps and params.
#![allow(dead_code)] // Each test file uses some of it

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_param::bank::ParamBanks;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::*;
use sb_fields::ObjectValue;
use sb_io::SoulsFile;
use sb_maps::read::MapFile;
use sb_msb::MsbParam;
use sb_params::{FormatFlags1, Param, ParamDef};
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde_json::Value;

pub struct Row {
    pub id: i32,
    pub name: &'static str,
    pub values: Vec<(&'static str, String)>,
}

pub fn row(id: i32, name: &'static str, values: &[(&'static str, i64)]) -> Row {
    Row { id, name, values: values.iter().map(|(field, value)| (*field, value.to_string())).collect() }
}

pub fn param(game: ProjectType, name: &str, rows: &[Row]) -> Param {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Smithbox.Data/Assets/PARAM");
    let folder = assets.join(format!("{game:?}/Defs"));
    let file = match name {
        "ItemLotParam_map" => "ItemLotParam",
        "AssetEnvironmentGeometryParam" => "AssetGeometryParam",
        "Bullet" => "BulletParam",
        name => name,
    };
    let xml = fs::read(folder.join(format!("{file}.xml"))).unwrap();
    let mut param = Param::from_paramdef(Arc::new(ParamDef::from_xml(&xml, true).unwrap()), false, u64::MAX).unwrap();
    // For names of paramdefs with more than 32 letters
    param.format_2d =
        FormatFlags1(FormatFlags1::FLAG01.0 | FormatFlags1::LONG_DATA_OFFSET.0 | FormatFlags1::OFFSET_PARAM_TYPE.0);
    for (index, row) in rows.iter().enumerate() {
        param.add_row(param.new_row(row.id, Some(row.name.to_owned()))).unwrap();
        for (field, text) in &row.values {
            let column = *param.column(field).unwrap();
            param.set_value(index, &column, &column.parse_value(text).unwrap()).unwrap();
        }
    }
    param
}

/// The file of all params, of a version that has every field of the paramdefs.
pub fn regulation(game: ProjectType, params: &[(&str, Vec<Row>)]) -> Vec<u8> {
    let file = |(id, (name, rows)): (i32, &(&str, Vec<Row>))| {
        BinderFile::new(
            FileFlags::FLAG1,
            id,
            Some(format!("{name}.param")),
            param(game, name, rows).to_bytes().unwrap(),
        )
    };
    let files = (0..).zip(params).map(file).collect();
    Bnd4 { files, version: "99999999".into(), ..Bnd4::default() }.to_bytes().unwrap()
}

pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
}

impl World {
    /// The files are below the project's folder.
    pub fn new(game: ProjectType, files: &[(String, Vec<u8>)], params: &[(&str, Vec<Row>)]) -> Self {
        Self::with(game, files, params, |_| {})
    }

    /// `more` registers other crates.
    pub fn with(
        game: ProjectType,
        files: &[(String, Vec<u8>)],
        params: &[(&str, Vec<Row>)],
        more: fn(&mut Registry),
    ) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("ed-map-param-links-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(folder.join("game")).unwrap();
        fs::write(folder.join("game/regulation.bin"), regulation(game, params)).unwrap();
        if matches!(game, ProjectType::ER | ProjectType::AC6) {
            for name in ["systemparam", "graphicsconfig", "eventparam"] {
                let folder = folder.join("project/param").join(name);
                fs::create_dir_all(&folder).unwrap();
                fs::write(folder.join(format!("{name}.parambnd.dcx")), regulation(game, &[])).unwrap();
            }
        }
        for (path, data) in files {
            let path = folder.join("project").join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        }
        fs::create_dir_all(folder.join("project")).unwrap();
        let shared = Shared::default();
        sb_settings::load_from(&shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_map_editor: true,
            enable_model_editor: true,
            enable_param_editor: true,
            ..Descriptor::default()
        };
        let text = sb_project::vfs::english();
        let model = ProjectModel::open(&descriptor, &shared.get::<Settings>(), &text, |_| Ok(())).unwrap().0;
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        registry.module("sb-core/props", sb_core::props::register);
        ed_param::register(&mut registry);
        ed_map::register(&mut registry);
        more(&mut registry);
        let host = Host::new(shared, registry);
        let fill = |project: &mut Project| {
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        let world = Self { host, id, folder };
        let cx = TaskContext::detached(&world.host, Some(id));
        // The params of these are in files that aren't made here
        let has_params = !params.is_empty() || !matches!(game, ProjectType::DS2S | ProjectType::DS3 | ProjectType::NR);
        for editor in ["param", "map"].into_iter().filter(|editor| has_params || *editor != "param") {
            world.host.shared.editor(editor).unwrap().clone().load(&cx).unwrap();
        }
        world
    }

    /// Calls a command as the page does, and waits for a task.
    pub fn call(&self, name: &str, args: Value) -> Result<Value> {
        let kind = self.host.registry().commands().find(|(known, _)| *known == name).unwrap().1;
        let mut answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        if kind == CommandKind::Task {
            let Answer::Json(id) = answer else { panic!() };
            answer = self.host.shared.tasks().wait(serde_json::from_str(&id).unwrap())?;
        }
        let Answer::Json(answer) = answer else { panic!() };
        Ok(serde_json::from_str(&answer).unwrap())
    }

    pub fn uid(&self, param: &str, id: i32) -> u32 {
        let find = |project: &Project| {
            let doc = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap();
            Ok(doc.row_uid(doc.rows_with_id(id).next().unwrap()))
        };
        self.host.read_project(self.id, find).unwrap()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

pub fn add(list: &mut dyn MsbParam, kind: &str, name: &str, values: Vec<(&str, sb_fields::Value)>) {
    let kind = list.kinds().iter().position(|known| known.name == kind).unwrap();
    let mut entry = ObjectValue::new(list.describe_kind(kind).unwrap());
    sb_fields::set(&mut entry, "Name", sb_fields::Value::String(name.to_owned())).unwrap();
    for (field, value) in values {
        sb_fields::set(&mut entry, field, value).unwrap();
    }
    list.insert(list.len(), &entry).unwrap();
}

pub fn msb(name: &str, map: &MapFile) -> (String, Vec<u8>) {
    (format!("map/mapstudio/{name}.msb.dcx"), map.to_bytes().unwrap())
}
