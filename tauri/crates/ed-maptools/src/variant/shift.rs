//! Rebuild from the source for every application, including reset. Undo
//! keeps the exact former files, and refuses if another editor saved newer
//! versions after the operation. A low detail twin is committed as a pair.
use super::{
    colour::{self, Shift},
    lineage::{Lineage, Record},
    names::{self, Layout},
    object,
    plan::Data,
    sources, HostView,
};
use ed_texture::bank::TextureBank;
use sb_assets::{tpf::Texture, Tpf};
use sb_containers::{read_file_with, write_file};
use sb_contract::{event::TexturesSaved, Action, AppError, Changes, Description, Event, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_project::{
    project_model::ProjectModel,
    vfs::{VfsPath, WriteOptions},
};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::Arc,
};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub(super) struct Set {
    name: String,
    suffixes: BTreeSet<String>,
    applied: Option<Shift>,
    textures: Vec<(String, String)>,
}

fn get<'a, T>(values: &'a BTreeMap<String, T>, key: &str) -> Option<&'a T> {
    values.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
}

fn suffix(name: &str, low: bool) -> String {
    let mut s = name.get(10..).unwrap_or_default().to_ascii_lowercase();
    if low && s.ends_with("_l") {
        s.truncate(s.len() - 2);
    }
    s
}

fn check_aet(old: &str, new: &str) -> Result<()> {
    if !names::grouped(old, "aet") || !names::grouped(new, "aet") || old.eq_ignore_ascii_case(new) {
        return Err(AppError::invalid("Invalid texture lineage"));
    }
    Ok(())
}

fn groups(data: &Data, record: &Record) -> Result<Vec<Set>> {
    let mut sets = BTreeMap::new();
    for (old, new) in &record.textures {
        let (name, suffixes) = if data.layout == Layout::Object {
            if old.to_ascii_lowercase().contains("_lit_") {
                continue;
            }
            let end = colour::suffix(new);
            (new[..new.len() - end.len()].to_owned(), BTreeSet::from([end.to_ascii_lowercase()]))
        } else {
            check_aet(old, new)?;
            let bytes = data.read(&data.layout.tpf(old, false))?;
            let (package, _) = read_file_with::<Tpf>(&bytes, &data.options)?;
            (new.clone(), package.textures.iter().map(|t| suffix(&t.name, false)).collect())
        };
        let row = sets.entry(name.to_ascii_lowercase()).or_insert_with(|| Set {
            applied: get(&record.shifts, &name).cloned(),
            name,
            suffixes: BTreeSet::new(),
            textures: Vec::new(),
        });
        row.suffixes.extend(suffixes);
        row.textures.push((old.clone(), new.clone()));
    }
    Ok(sets.into_values().collect())
}

pub(super) fn sets(cx: TaskContext, variant: String) -> Result<Vec<Set>> {
    let data = Data::new(&cx)?;
    if data.model.descriptor.project_type == sb_contract::ProjectType::BB {
        return Ok(Vec::new());
    }
    let name = data.layout.normalize(&variant)?;
    match Lineage::load(&data.model)?.find(&name) {
        None => Ok(Vec::new()),
        Some(r) => groups(&data, r),
    }
}

#[derive(Deserialize, TS)]
pub(super) struct Change {
    variant: String,
    host: HostView,
    set: Set,
    shift: Shift,
}

struct Snapshot {
    bytes: Arc<[u8]>,
    textures: HashMap<String, Texture>,
}

impl Snapshot {
    fn new(bytes: Arc<[u8]>, textures: Vec<Texture>) -> Self {
        Self { bytes, textures: textures.into_iter().map(|t| (t.name.to_ascii_lowercase(), t)).collect() }
    }
}

struct File {
    path: VfsPath,
    before: Snapshot,
    after: Snapshot,
    object: Option<object::Locations>,
}

impl File {
    fn image(&self, forward: bool) -> &Snapshot {
        if forward {
            &self.after
        } else {
            &self.before
        }
    }
    fn change(&self, forward: bool) -> (&VfsPath, &[u8], &[u8]) {
        (&self.path, &self.image(!forward).bytes, &self.image(forward).bytes)
    }
}

fn object_file(cx: &TaskContext, data: &Data, record: &Record, set: &Set, shift: &Shift) -> Result<File> {
    let target = data.layout.normalize(&record.variant)?;
    let path = VfsPath::new(&data.layout.model(&target))?;
    let bytes = data.model.files.project().read(&path)?;
    let mut paths = BTreeMap::new();
    for (old, new) in &set.textures {
        let mut sources = record.texture_sources.iter().filter(|(name, _)| name.eq_ignore_ascii_case(new));
        let (_, path) = sources.next().ok_or_else(|| AppError::not_found(format!("No source for {new}")))?;
        if sources.next().is_some() {
            return Err(AppError::conflict(format!("Multiple object texture sources for {new}")));
        }
        let path = VfsPath::new(path)?;
        if !["tpf", "dcx", "bhd", "objbnd", "texbnd"].iter().any(|ext| path.has_extension(ext)) {
            return Err(AppError::invalid("Invalid source texture container"));
        }
        if paths.insert(old.to_ascii_lowercase(), vec![path.as_str().to_owned()]).is_some() {
            return Err(AppError::conflict(format!("Duplicate object texture source {old}")));
        }
    }
    let source = sources::read(cx, data, &paths)?;
    let mut next = BTreeMap::new();
    for (old, new) in &set.textures {
        let img = &source.get(&old.to_ascii_lowercase()).ok_or_else(|| AppError::not_found(old))?.texture;
        let replacement = if shift.uses(colour::suffix(new)) {
            shift.apply(&Tpf { platform: img.platform, ..Tpf::default() }, img)?
        } else {
            img.clone()
        };
        if next.insert(new.to_ascii_lowercase(), replacement).is_some() {
            return Err(AppError::conflict(format!("Duplicate object texture target {new}")));
        }
    }
    let updated = object::replace(&bytes, &next, &data.options)?;
    Ok(File {
        path,
        before: Snapshot::new(bytes, updated.before),
        after: Snapshot::new(updated.bytes.into(), updated.after),
        object: Some(updated.locations),
    })
}

fn asset_files(data: &Data, set: &Set, shift: &Shift) -> Result<Vec<File>> {
    let [(old, new)] = set.textures.as_slice() else { return Err(AppError::invalid("Expected one AET")) };
    check_aet(old, new)?;
    let mut files = Vec::new();
    for low in [false, true] {
        let source = data.layout.tpf(old, low);
        if low && !data.exists(&source) {
            continue;
        }
        let path = VfsPath::new(&data.layout.tpf(new, low))?;
        let bytes = data.model.files.project().read(&path)?;
        let (now, _) = read_file_with::<Tpf>(&bytes, &data.options)?;
        let (mut package, compression) = read_file_with::<Tpf>(&data.read(&source)?, &data.options)?;
        let mut textures = Vec::new();
        for texture in &package.textures {
            let mut after =
                if shift.uses(&suffix(&texture.name, low)) { shift.apply(&package, texture)? } else { texture.clone() };
            after.name = names::replace(&after.name, old, new);
            textures.push(after);
        }
        if !textures.iter().map(|t| &t.name).eq(now.textures.iter().map(|t| &t.name)) {
            return Err(AppError::conflict(format!("The textures in {path} have changed")));
        }
        package.textures = textures;
        let result = write_file(&package, compression)?;
        files.push(File {
            path,
            before: Snapshot::new(bytes, now.textures),
            after: Snapshot::new(result.into(), package.textures),
            object: None,
        });
    }
    Ok(files)
}

struct Step {
    variant: String,
    origin: Record,
    set: String,
    before: Option<Shift>,
    after: Option<Shift>,
    files: Vec<File>,
}

impl Step {
    fn update_record(&self, lineage: &mut Lineage, forward: bool) -> Result<()> {
        let record = lineage.update(&self.variant)?;
        let (previous, desired) = if forward { (&self.before, &self.after) } else { (&self.after, &self.before) };
        if record.source != self.origin.source
            || record.created != self.origin.created
            || record.textures != self.origin.textures
            || record.texture_sources != self.origin.texture_sources
            || get(&record.shifts, &self.set) != previous.as_ref()
        {
            return Err(AppError::conflict("The variant colour shift has changed"));
        }
        record.shifts.retain(|k, _| !k.eq_ignore_ascii_case(&self.set));
        if let Some(s) = desired {
            record.shifts.insert(self.set.clone(), s.clone());
        }
        Ok(())
    }

    fn run(&self, p: &mut Project, forward: bool) -> Result<Changes> {
        let files = &p.parts.get::<ProjectModel>()?.files;
        if p.is_saving() || files.writes_redirected() {
            return Err(AppError::conflict("A save is in progress"));
        }
        if !(1..=2).contains(&self.files.len()) {
            return Err(AppError::invalid("Missing texture files"));
        }
        for item in &self.files {
            let path = &item.path;
            if let Ok(bank) = p.parts.get::<TextureBank>() {
                if let Some(container) = bank.find(path) {
                    if p.documents().is_unsaved(container.doc) {
                        return Err(AppError::conflict(format!("Unsaved textures in {path}")));
                    }
                    if let Some(locations) = &item.object {
                        locations.verify(container, &item.image(!forward).textures)?;
                    }
                }
            }
            if let Ok(bank) = p.parts.get::<ed_model::model_core::ModelBank>() {
                if let Some(container) = bank.container_at(path) {
                    if bank.docs().any(|doc| doc.container == container.id && p.documents().is_unsaved(doc.id)) {
                        return Err(AppError::conflict(format!("Unsaved model in {path}")));
                    }
                }
            }
        }
        let settings = p.shared.get::<Settings>();
        let options = WriteOptions {
            prev: settings.project.Project_Enable_Backup_Saves,
            backup: settings.project.Project_Enable_Comprehensive_Backups,
        };
        let changes: Vec<_> = self.files.iter().map(|item| item.change(forward)).collect();
        Lineage::write_shift(files, &changes, &options, |lineage| self.update_record(lineage, forward))?;
        if let Ok(bank) = p.parts.get_mut::<TextureBank>() {
            for item in &self.files {
                bank.refresh_saved_textures(&item.path, &item.image(forward).textures);
            }
        }
        let files = self.files.iter().map(|f| f.path.as_str().to_owned()).collect();
        p.emit(Event::TexturesSaved(TexturesSaved { project: p.id, files }));
        Ok(Changes::default())
    }
}
impl Action for Step {
    fn apply(&mut self, p: &mut Project, _: bool) -> Result<Changes> {
        self.run(p, true)
    }
    fn undo(&mut self, p: &mut Project) -> Result<Changes> {
        self.run(p, false)
    }
    fn describe(&self) -> Description {
        Description::new(format!(
            "{} colour shift for {}",
            if self.after.is_some() { "Apply" } else { "Reset" },
            self.set
        ))
    }
}

pub(super) fn apply(cx: TaskContext, args: Change) -> Result<()> {
    let data = Data::new(&cx)?;
    if data.model.descriptor.project_type == sb_contract::ProjectType::BB {
        return Err(AppError::refused("Cannot write shifted console textures"));
    }
    let name = data.layout.normalize(&args.variant)?;
    let lineage = Lineage::load(&data.model)?;
    let record = lineage.find(&name).ok_or_else(|| AppError::not_found("Not a model variant"))?;
    data.layout.target(&name, &record.source)?;
    let set = groups(&data, record)?
        .into_iter()
        .find(|s| *s == args.set)
        .ok_or_else(|| AppError::conflict("The texture set has changed"))?;
    let shift = args.shift;
    if !(-180.0..=180.0).contains(&shift.hue)
        || !(0.0..=10.0).contains(&shift.value)
        || !(0.0..=10.0).contains(&shift.saturation)
        || (!shift.identity() && !set.suffixes.iter().any(|s| shift.uses(s)))
    {
        return Err(AppError::invalid("Invalid colour shift"));
    }
    let files = if data.layout == Layout::Object {
        vec![object_file(&cx, &data, record, &set, &shift)?]
    } else {
        asset_files(&data, &set, &shift)?
    };
    let step = Step {
        variant: name,
        origin: record.clone(),
        set: set.name,
        before: set.applied,
        after: (!shift.identity()).then_some(shift),
        files,
    };
    cx.check()?;
    cx.edit(|p| {
        let history = args.host.history(p)?;
        p.execute(history, Box::new(step))?;
        Ok(())
    })
}
