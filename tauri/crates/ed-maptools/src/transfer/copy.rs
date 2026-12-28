//! Add missing TPFs to the least full packed binders. Prepare outside the project lock,
//! then insert in the live Texture Editor and use its normal paired save and notifications.
use std::collections::{BTreeSet, HashMap, HashSet};

use ed_texture::bank::{self, ContainerFile, TextureBank, TpfContent};
use ed_texture::edit::{self, EditTextures, TextureChange, TextureViews};
use indexmap::IndexMap;
use sb_assets::{tpf::names::packed_files, Tpf};
use sb_containers::{read_file_with, BinderFile, Bxf3Reader, Bxf4Reader, DcxType, ReadOptions};
use sb_contract::{AppError, DocId, Project, Result, SaveReport, TaskContext};
use sb_edit::{edit_and_save, Edit};
use sb_project::project_model::{containers_game, read_options, ProjectModel};
use sb_project::vfs::{FileSystem, ProjectFiles, VfsPath};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{model::data_path, profile::stem, textures};

#[derive(Deserialize, TS)]
pub(super) struct TextureChoice {
    name: String,
    source: String,
}

#[derive(Deserialize, TS)]
pub(super) struct CopyTextures {
    view: u32,
    id: u32,
    requests: Vec<TextureChoice>,
    targets: Vec<String>,
    confirmed: Vec<DirtyBinder>,
}

#[derive(Deserialize, TS)]
pub(super) struct Destinations {
    view: u32,
    id: u32,
    targets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
pub(crate) struct DirtyBinder {
    path: String,
    doc: DocId,
    version: u32,
}

pub(super) fn dirty(project: &Project, args: Destinations) -> Result<Vec<DirtyBinder>> {
    let scan = textures::snapshot(project, args.view, args.id)?;
    let mut paths = Vec::new();
    for path in args.targets {
        if !scan.target_binders.contains(&path) {
            return Err(AppError::invalid("Invalid texture destination"));
        }
        paths.push(VfsPath::new(&path)?);
    }
    DirtyBinder::collect(project, &paths)
}

impl DirtyBinder {
    pub(crate) fn collect(project: &Project, paths: &[VfsPath]) -> Result<Vec<Self>> {
        let bank = project.parts.get::<TextureBank>()?;
        let mut list = Vec::new();
        for path in paths {
            let Some(container) = bank.find(path) else { continue };
            let doc = container.doc;
            if project.documents().is_unsaved(doc) {
                let version =
                    project.documents().version(doc).ok_or_else(|| AppError::not_found("Texture binder closed"))?;
                list.push(Self { path: path.as_str().to_owned(), doc, version });
            }
        }
        Ok(list)
    }

    pub(crate) fn check(project: &Project, doc: DocId, path: &VfsPath, confirmed: &[Self]) -> Result<u32> {
        let version = project.documents().version(doc).ok_or_else(|| AppError::not_found("Texture binder closed"))?;
        let matching = confirmed.iter().find(|entry| entry.path == path.as_str());
        if matching.is_some_and(|entry| entry.doc != doc || entry.version != version) {
            return Err(AppError::conflict(format!("{path} changed after the save confirmation")));
        }
        if matching.is_none() && project.documents().is_unsaved(doc) {
            return Err(AppError::conflict(format!("{path} contains unsaved texture edits")));
        }
        Ok(version)
    }
}

#[derive(Default, Serialize, TS)]
pub(super) struct Copied {
    added: usize,
    low_detail: usize,
    skipped: Vec<String>,
    errors: Vec<String>,
    report: SaveReport,
}

struct Target {
    doc: DocId,
    version: u32,
    size: u64,
}

struct Source {
    name: String,
    file: BinderFile,
    tpf: Tpf,
    compression: DcxType,
}

fn read_source(
    files: &ProjectFiles,
    path: &VfsPath,
    options: &ReadOptions,
    wanted: &HashSet<String>,
) -> Result<HashMap<String, BinderFile>> {
    let [header, data] = files.read_pair(path, &data_path(path)?, |file| files.fs().read(file))?;
    let data = data.to_vec();
    let mut found = HashMap::new();
    macro_rules! collect {
        ($ty:ty) => {{
            let reader = <$ty>::new(&header, data, options)?;
            for file in &reader.files {
                let Some(path) = file.name.as_deref().filter(|name| bank::is_tpf_name(name)) else { continue };
                let name = stem(path);
                if !wanted.contains(&name) || found.contains_key(&name) {
                    continue;
                }
                let bytes = reader.read_file(file)?.into_owned();
                let mut entry = BinderFile::new(file.flags, file.id, Some(path.to_owned()), bytes);
                if file.flags.is_compressed() {
                    entry.compression_type = sb_containers::decompress_with(reader.stored_bytes(file)?, options)?.1;
                } else {
                    entry.compression_type = DcxType::Zlib;
                }
                found.insert(name, entry);
            }
        }};
    }
    if header.starts_with(b"BHF3") {
        collect!(Bxf3Reader);
    } else {
        collect!(Bxf4Reader);
    }
    Ok(found)
}

fn destination(
    cx: &TaskContext,
    fs: &dyn FileSystem,
    path: &VfsPath,
    options: &ReadOptions,
    confirmed: &[DirtyBinder],
) -> Result<Target> {
    let doc = bank::open(cx, path)?;
    let headers = packed_files(&fs.read(path)?, options).ok_or_else(|| AppError::invalid("Invalid texture binder"))?;
    let size = headers
        .iter()
        .map(|file| {
            let n = if file.uncompressed_size >= 0 { file.uncompressed_size } else { file.compressed_size };
            n.max(0) as u64
        })
        .sum();
    let version = cx.read(|project| DirtyBinder::check(project, doc, path, confirmed))?;
    Ok(Target { doc, version, size })
}

fn insert(
    project: &Project,
    targets: &mut [Target],
    sources: Vec<(Source, bool)>,
    report: &mut Copied,
) -> Result<(BTreeSet<DocId>, Vec<TextureChange>)> {
    let bank = project.parts.get::<TextureBank>()?;
    let mut held = HashSet::new();
    let mut indices = vec![];
    let mut numbers = vec![];
    let mut templates = vec![];
    let mut changed = BTreeSet::new();
    let mut edits = vec![];
    for target in targets.iter() {
        project.check_version(target.doc, target.version)?;
        let container = bank.container(target.doc)?;
        held.extend(container.files().iter().filter(|f| bank::is_tpf_name(&f.name)).map(|f| stem(&f.name)));
        numbers.push(container.files().iter().map(|f| f.number).max().unwrap_or(-1));
        indices.push(container.files().len());
        templates.push(container.tpfs().next().map(|(file, _)| file.clone()));
    }
    let mut inserted_primary = false;
    for (item, low) in sources {
        // A low-detail companion is part of this request only if we actually
        // inserted the preceding primary texture. The live editor can be newer
        // than the on-disk scan.
        if low && !inserted_primary {
            continue;
        }
        inserted_primary = !low;
        if !held.insert(item.name.clone()) {
            inserted_primary = false;
            if !low {
                report.skipped.push(item.name);
            }
            continue;
        }
        let Some((i, target)) = targets.iter_mut().enumerate().min_by_key(|(_, target)| target.size) else {
            return Err(AppError::invalid("No destination texture binder"));
        };
        let like = templates[i].as_ref();
        let (_, base, ext) = edit::split_name(item.file.name.as_deref().unwrap_or_default());
        let (folder, _, ext) = like.map_or(("", "", ext), |f| edit::split_name(&f.name));
        let name = format!("{folder}{base}{ext}");
        let number = numbers[i].checked_add(1).ok_or_else(|| AppError::invalid("Texture binder ID overflow"))?;
        let ids = item.tpf.textures.iter().map(|_| project.new_id()).collect();
        let content = TpfContent::new(item.tpf, ids, item.compression);
        let mut file = ContainerFile::new(project.new_id(), name, number, like, content);
        file.flags = like.map_or(item.file.flags, |f| f.flags);
        file.compression = item.file.compression_type;
        if like.is_none() {
            templates[i] = Some(file.clone());
        }
        edits.push(TextureChange::InsertTpf { container: target.doc, index: indices[i], file });
        indices[i] += 1;
        numbers[i] = number;
        target.size += item.file.bytes.len() as u64;
        changed.insert(target.doc);
        if low {
            report.low_detail += 1;
        } else {
            report.added += 1;
        }
    }
    Ok((changed, edits))
}

pub(super) fn copy(cx: TaskContext, args: CopyTextures) -> Result<Copied> {
    let (plan, files, options) = cx.read(|p| {
        if !p.parts.contains::<TextureBank>() {
            return Err(AppError::refused("Enable the Texture Editor before copying textures"));
        }
        let model = p.parts.get::<ProjectModel>()?;
        let options = read_options(containers_game(model.descriptor.project_type)?, &p.shared.get::<Settings>());
        Ok((textures::snapshot(p, args.view, args.id)?, model.files.clone(), options))
    })?;
    let mut report = Copied::default();
    let mut targets = vec![];
    let mut seen = HashSet::new();
    for path in &args.targets {
        if !plan.target_binders.contains(path) || !seen.insert(path) {
            return Err(AppError::invalid("Invalid texture destination"));
        }
        cx.check()?;
        targets.push(destination(&cx, files.fs(), &VfsPath::new(path)?, &options, &args.confirmed)?);
    }
    if targets.is_empty() || args.requests.is_empty() {
        return Err(AppError::invalid("Choose textures and destination binders"));
    }
    let mut grouped = IndexMap::<_, Vec<_>>::new();
    let allowed = plan.missing.iter().map(|m| (m.name.as_str(), &m.sources)).collect::<HashMap<_, _>>();
    for request in &args.requests {
        if !allowed.get(request.name.as_str()).is_some_and(|s| s.contains(&request.source)) {
            return Err(AppError::invalid("Invalid texture source"));
        }
        grouped.entry(&request.source).or_default().push(&request.name);
    }
    let mut sources = Vec::new();
    let mut done = 0;
    for (path, names) in grouped {
        cx.check()?;
        let wanted = names.iter().flat_map(|s| [s.to_string(), format!("{s}_l")]).collect();
        let mut entries = match read_source(&files, &VfsPath::new(path)?, &options, &wanted) {
            Ok(files) => files,
            Err(e) => {
                report.errors.push(format!("{path}: {e}"));
                done += names.len();
                continue;
            }
        };
        for request in names {
            cx.progress(done, args.requests.len())?;
            cx.message(request);
            done += 1;
            for (name, low) in [(request.clone(), false), (format!("{request}_l"), true)] {
                let Some(file) = entries.remove(&name) else {
                    if !low && !sources.iter().any(|(s, _): &(Source, bool)| s.name == name) {
                        report.errors.push(format!("Missing {name} in {path}"));
                    }
                    break;
                };
                match read_file_with::<Tpf>(&file.bytes, &options) {
                    Ok((tpf, compression)) => sources.push((Source { name, file, tpf, compression }, low)),
                    Err(e) => {
                        report.errors.push(format!("{path}, {name}: {e}"));
                        break;
                    }
                }
            }
        }
    }
    cx.check()?;
    let docs = std::cell::RefCell::new(BTreeSet::new());
    let saved = edit_and_save(
        &cx,
        |project| {
            textures::snapshot(project, args.view, args.id)?;
            let (changed, edits) = insert(project, &mut targets, sources, &mut report)?;
            if !edits.is_empty() {
                let view = project.parts.get::<TextureViews>()?.active();
                let action = EditTextures::new(view, "Transfer map textures", edits);
                project.execute(edit::history(view), Box::new(action))?;
            }
            docs.replace(changed);
            textures::consume(project, args.view, args.id)
        },
        |p| docs.borrow().iter().map(|&id| bank::pending_file(p, id)).collect(),
    )?;
    report.report = saved;
    Ok(report)
}
