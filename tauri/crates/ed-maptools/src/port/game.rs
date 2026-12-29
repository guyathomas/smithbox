//! A port sees two project file systems. The loaded project supplies the destination.
//! Reuse an open source project's archives where possible and always read saved files.
use parking_lot::Mutex;
use sb_containers::{read_file_with, unwrap_dcx, BinderFile, Bnd3, Bnd4, Bxf3, Bxf4, DcxType, ReadOptions};
use sb_contract::{AppError, Descriptor, ProjectType, Result, TaskContext};
use sb_core::app_host;
use sb_io::SoulsFile;
use sb_project::{
    project_model::{compress_for_save, containers_game, read_options, save_compression, ProjectModel},
    vfs::{ProjectFiles, VfsPath},
};
use sb_settings::Settings;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

pub(super) fn hex_digest(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut text = String::with_capacity(2 * bytes.len());
    for byte in bytes {
        write!(text, "{byte:02x}").unwrap();
    }
    text
}

type Snapshot = Option<sha2::digest::Output<Sha256>>;
fn hash(data: Option<&[u8]>) -> Snapshot {
    data.map(Sha256::digest)
}

pub struct Game {
    pub kind: ProjectType,
    pub paths: BTreeSet<String>,
    pub files: ProjectFiles,
    pub options: ReadOptions,
    /// Names are reserved even when the corresponding model file is missing.
    pub(super) occupied_models: BTreeSet<String>,
    seen: Mutex<BTreeMap<VfsPath, Snapshot>>,
}

pub fn open(cx: &TaskContext, source: &Descriptor) -> Result<ProjectModel> {
    for id in cx.host().projects() {
        let found = cx.host().read_project(id, |p| {
            let model = p.parts.get::<ProjectModel>()?;
            Ok((&model.descriptor == source).then(|| model.clone()))
        });
        if let Ok(Some(model)) = found {
            return Ok(model);
        }
    }
    let text = app_host::text(cx.shared());
    let (model, warnings) = ProjectModel::open(source, &cx.shared().get::<Settings>(), &text, |_| cx.check())?;
    warnings.iter().for_each(app_host::log_warning);
    Ok(model)
}

impl Game {
    pub fn from_model(cx: &TaskContext, model: &ProjectModel) -> Result<Self> {
        let settings = cx.shared().get::<Settings>();
        let kind = model.descriptor.project_type;
        let options = read_options(containers_game(kind)?, &settings);
        let mut scan = settings.project.clone();
        scan.Project_Scan_Directory_Strict_Mode = false;
        let (more, warnings) = model.locator.find_new(&model.files, &scan, &app_host::text(cx.shared()));
        warnings.iter().for_each(app_host::log_warning);
        let paths = model
            .locator
            .files()
            .iter()
            .chain(model.locator.unvalidated())
            .chain(&more)
            .filter(|p| !p.is_low_detail() && !p.path.key().starts_with("/.smithbox"))
            .map(|p| p.path.key().to_owned())
            .collect();
        Ok(Self {
            kind,
            options,
            files: model.files.clone(),
            paths,
            occupied_models: BTreeSet::new(),
            seen: Mutex::default(),
        })
    }

    pub fn exists(&self, path: &str) -> bool {
        VfsPath::new(path).is_ok_and(|p| {
            if self.files.fs().exists(&p) {
                true
            } else {
                self.seen.lock().entry(p).or_insert(None);
                false
            }
        })
    }
    pub fn read(&self, path: &str) -> Result<Arc<[u8]>> {
        self.optional(path)?.ok_or_else(|| AppError::not_found(format!("Missing file: {path}")))
    }
    pub fn optional(&self, path: &str) -> Result<Option<Arc<[u8]>>> {
        if let Some(data) = self.project(path)? {
            Ok(Some(data))
        } else {
            self.files.fs().try_read(&VfsPath::new(path)?)
        }
    }
    pub fn original(&self, path: &str) -> Result<Option<Arc<[u8]>>> {
        self.files.vanilla().try_read(&VfsPath::new(path)?)
    }
    pub fn project(&self, path: &str) -> Result<Option<Arc<[u8]>>> {
        let p = VfsPath::new(path)?;
        let data = self.files.project().try_read(&p)?;
        self.seen.lock().entry(p).or_insert_with(|| hash(data.as_deref()));
        Ok(data)
    }
    pub fn observe(&self, path: &VfsPath) -> Result<()> {
        if !self.seen.lock().contains_key(path) {
            self.project(path.as_str())?;
        }
        Ok(())
    }
    /// Reuse the first read. The reservation checks the same bytes again just before writing.
    pub(super) fn observed_digest(&self, path: &VfsPath) -> Option<String> {
        self.seen.lock().get(path)?.as_ref().map(|digest| hex_digest(digest))
    }
    /// Re-read after reserving the entire set. A project file that appeared in
    /// front of a vanilla file while it was being converted also counts as changed.
    pub fn unchanged(&self, path: &VfsPath) -> Result<()> {
        let current = self.files.project().try_read(path)?;
        if self.seen.lock().get(path) != Some(&hash(current.as_deref())) {
            return Err(AppError::conflict(format!("The project file {path} changed during the port.")));
        }
        Ok(())
    }
    pub fn decode<T: SoulsFile>(&self, bytes: &[u8]) -> Result<(T, DcxType)> {
        Ok(read_file_with(bytes, &self.options)?)
    }
    pub fn file<T: SoulsFile>(&self, path: &str) -> Result<T> {
        let data = self.read(path)?;
        self.decode(&data).map(|(f, _)| f).map_err(|e| e.with_details(path))
    }
    pub fn binder(&self, data: &[u8]) -> Result<Vec<BinderFile>> {
        let (inner, _) = unwrap_dcx(data, &self.options)?;
        Ok(if inner.starts_with(b"BND3") {
            self.decode::<Bnd3>(data)?.0.files
        } else {
            self.decode::<Bnd4>(data)?.0.files
        })
    }
    pub fn pack(&self, cx: &TaskContext, plain: Vec<u8>, compression: DcxType) -> Result<Vec<u8>> {
        let compression = save_compression(self.kind, &cx.shared().get::<Settings>(), compression);
        compress_for_save(plain, compression, &app_host::text(cx.shared()))
    }
    /// A concurrent texture or collision save publishes both halves together.
    /// Take the same reservation while reading their bytes, then decode outside it.
    fn split_bytes(&self, path: &str) -> Result<[Arc<[u8]>; 2]> {
        let base = path.strip_suffix("bhd").ok_or_else(|| AppError::invalid("Expected a split binder header."))?;
        let header = VfsPath::new(path)?;
        let data = VfsPath::new(&format!("{base}bdt"))?;
        self.files.read_pair(&header, &data, |file| self.read(file.as_str()))
    }
    pub fn bxf(&self, path: &str) -> Result<Bxf4> {
        let [header, data] = self.split_bytes(path)?;
        Ok(Bxf4::read_with(&header, &data, &self.options)?)
    }
    pub fn split(&self, path: &str) -> Result<Vec<BinderFile>> {
        let [header, data] = self.split_bytes(path)?;
        Ok(if header.starts_with(b"BHF3") {
            Bxf3::read_with(&header, &data, &self.options)?.files
        } else {
            Bxf4::read_with(&header, &data, &self.options)?.files
        })
    }
    pub fn map_folder(&self, id: &str) -> String {
        if matches!(self.kind, ProjectType::ER | ProjectType::NR) {
            format!("/map/{}/{id}/", &id[..3])
        } else {
            format!("/map/{id}/")
        }
    }
    pub fn msb_path(&self, id: &str) -> String {
        let ext = if self.kind == ProjectType::DS1R { ".msb" } else { ".msb.dcx" };
        format!("/map/mapstudio/{id}{ext}")
    }
    pub fn under<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = &'a String> {
        self.paths.range(prefix.to_string()..).take_while(move |s| s.starts_with(prefix))
    }
    pub fn pieces(&self, id: &str) -> Vec<String> {
        let folder = self.map_folder(id);
        self.under(&folder).filter(|p| p.ends_with(".mapbnd.dcx")).cloned().collect()
    }
    pub fn model_map_id(&self, id: &str) -> Option<String> {
        let alias = format!("{}00", &id[..id.len() - 2]);
        [id.to_owned(), alias].into_iter().find(|s| self.under(&self.map_folder(s)).next().is_some())
    }
    pub fn maps(&self, source: bool) -> Vec<String> {
        let ext = if self.kind == ProjectType::DS1R { ".msb" } else { ".msb.dcx" };
        self.under("/map/mapstudio/")
            .filter_map(|path| {
                let id = path.strip_suffix(ext)?.rsplit('/').next()?;
                if !map_id(id) {
                    return None;
                }
                // Match the legacy converter: BB layouts can reference their base
                // map's models. BB and DS1R also ship loose pieces with no binder.
                let legacy = source && matches!(self.kind, ProjectType::DS3 | ProjectType::BB | ProjectType::DS1R);
                let base = if legacy { self.model_map_id(id) } else { None };
                let model = base.as_deref().unwrap_or(id);
                let folder = self.map_folder(model);
                let pieces =
                    self.under(&folder).any(|p| p.ends_with(".mapbnd.dcx") || legacy && p.ends_with(".flver.dcx"));
                let hit = |layer| self.exists(&format!("{folder}{layer}{}.hkxbhd", &model[1..]));
                (pieces || source && (hit('h') || legacy && hit('l'))).then(|| id.to_owned())
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}

pub fn map_id(name: &str) -> bool {
    name.len() == 12
        && name.bytes().enumerate().all(|(i, c)| match i {
            0 => c == b'm',
            3 | 6 | 9 => c == b'_',
            _ => c.is_ascii_digit(),
        })
}

pub fn leaf(name: &str) -> &str {
    let file = name.rsplit(['/', '\\']).next().unwrap_or_default();
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

pub fn stem(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or_default().split('.').next().unwrap_or_default()
}

pub fn instance(name: &str) -> Option<i32> {
    name.rsplit_once('_')?.1.parse().ok()
}
