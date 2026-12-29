//! Three-way direct regulation merges. The inputs are read in isolation. Only the user's own project
//! participates with unsaved edits. Rebuilds start with the game, keeping untouched entries byte for byte.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sb_containers::{decrypt_regulation, encrypt_regulation};
use sb_contract::{AppError, InFile, Project, ProjectType, Result, TaskContext};
use sb_core::merge::other_project;
use sb_io::SoulsFile;
use sb_params::{parse_integer, Param};
use sb_project::project_model::{containers_game, ProjectModel};
use sb_project::vfs::{FileSystem, Source as FileSource, VfsPath};
use sb_settings::{FileIdentity, Localization};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::output::Target;
use super::{Base, Plan, Strategy};
use crate::bank::{param_name, read_other, regulation_revision, version_text, Bank, ParamBanks, ParamDoc};
use crate::delta_patcher::{changed_rows, diff_groups, import_merged, DeltaPatch, ImportTarget, ParamDelta};
use crate::upgrader::{rebuild_from, upgrade, Context, Params, Regulation};

pub fn supports_files(game: ProjectType) -> bool {
    matches!(game, ProjectType::ER | ProjectType::AC6 | ProjectType::NR | ProjectType::DS3)
}

fn regulation_path(game: ProjectType) -> &'static str {
    if game == ProjectType::DS3 {
        "Data0.bdt"
    } else {
        "regulation.bin"
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "DirectMergeSource")]
pub enum Source {
    Project { guid: String },
    File { path: String },
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ParamMergeSourceInfo")]
pub struct SourceInfo {
    pub name: String,
    pub original_version: String,
    pub upgraded: bool,
    pub params: usize,
    pub changed: usize,
}

#[derive(Debug, Clone)]
pub struct Analysis {
    pub plan: Plan,
    pub sources: Vec<SourceInfo>,
    pub warnings: Vec<String>,
    pub inputs: Vec<PathBuf>,
}

fn version(v: u64) -> String {
    version_text(v).unwrap_or_else(|| v.to_string())
}

/// Compare a copy of any regulation with the loaded project's base. The upgrader reconstructs both
/// sides of each step. It is possible for the loaded project to be behind the game itself.
fn delta(
    cx: &TaskContext,
    base: &Base,
    name: &str,
    from: u64,
    params: Params,
    auto_upgrade: bool,
    warnings: &mut Vec<String>,
) -> Result<DeltaPatch> {
    let words = &base.words;
    let mut patch = base.patch(format!("Regulation: {name}"));
    let (params, baseline) =
        if from == base.version {
            (params, None)
        } else {
            let label = |key| words.format(key, &[&version(from), &version(base.version)]);
            if !auto_upgrade {
                return Err(AppError::invalid(label("PARAM_AutoMerge_Error_Mismatched_Param_Version")));
            }
            if !matches!(base.game, ProjectType::ER | ProjectType::AC6 | ProjectType::NR) {
                return Err(AppError::unsupported(label("PARAM_AutoMerge_Error_Auto_Reg_Upgrade_Not_Available")));
            }
            if from > base.version {
                return Err(AppError::invalid(label("PARAM_AutoMerge_Error_Auto_Reg_Upgrade_Not_Supported")));
            }
            let rebuilt = rebuild_from(&cx.part(0., 0.5), from)?
                .map_err(|v| AppError::not_found(format!("Missing regulation upgrade to {}", version(v))))?;
            let count = rebuilt
                .diffs
                .iter()
                .position(|step| step.to_version == base.version)
                .ok_or_else(|| AppError::invalid(label("PARAM_AutoMerge_Error_Mismatched_Param_Version")))?
                + 1;
            let (params, conflicts) =
                upgrade(params, &rebuilt.diffs[..count], &rebuilt.versions[..=count], &cx.part(0.5, 1.))?;
            let n: usize = conflicts.iter().map(|c| c.fields.len().max(1)).sum();
            if n > 0 {
                warnings.push(words.format("PARAM_AutoMerge_Warning_Auto_Upgrade_Conflicts", &[&name, &n]));
            }
            warnings.push(words.format(
                "PARAM_AutoMerge_Warning_Auto_Upgrade_Complete",
                &[&name, &version(from), &version(base.version)],
            ));
            (params, Some(rebuilt.versions[count].clone()))
        };
    for (key, param) in params {
        cx.check()?;
        let old = baseline
            .as_ref()
            .and_then(|params| params.get(&key))
            .map(Arc::as_ref)
            .or_else(|| base.vanilla.get(&key).map(ParamDoc::param));
        let Some(old) = old else {
            warnings.push(words.format("PARAM_AutoMerge_Error_Build_Delta_Skipped_Param", &[&key]));
            continue;
        };
        let mut delta = ParamDelta { name: key, ..Default::default() };
        if base.tables.contains(&delta.name) {
            delta.groups = diff_groups(&param, old)?
        } else {
            delta.rows = changed_rows(&param, old)?
        }
        if !delta.rows.is_empty() || !delta.groups.is_empty() {
            patch.params.push(delta)
        }
    }
    patch.params.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(patch)
}

fn params_of(bank: &Bank) -> (u64, Params) {
    (bank.version(), bank.docs().map(|doc| (doc.name.clone(), doc.shared().clone())).collect())
}

fn read_regulation(bytes: &[u8], context: &Context) -> Result<Regulation> {
    if context.game == ProjectType::DS3 {
        let (binder, _) = decrypt_regulation(bytes, containers_game(context.game)?, &context.options)?;
        let version = parse_integer(&binder.version).map_err(|_| AppError::invalid("Invalid Data0.bdt version"))?;
        Regulation::from_binder(binder, version, context)
    } else {
        Regulation::read(bytes, context)
    }
}

pub(crate) fn path(text: &str) -> PathBuf {
    PathBuf::from(text.trim().trim_matches('"').trim())
}

/// Keep both the user's name and its original target. The source can be
/// moved or its parent redirected before the merge is exported.
pub(super) fn remember_input(inputs: &mut Vec<PathBuf>, path: &Path) -> Result<PathBuf> {
    let selected = std::path::absolute(path).in_file(path)?;
    let real = path.canonicalize().in_file(path)?;
    if selected != real {
        inputs.push(selected);
    }
    inputs.push(real.clone());
    Ok(real)
}

fn remember_source(inputs: &mut Vec<PathBuf>, source: FileSource) -> Result<()> {
    match source {
        FileSource::Project(file) | FileSource::GameFolder(file) => {
            remember_input(inputs, &file)?;
        }
        FileSource::Archive(header) => {
            // The VFS identifies the archive by its header. The actual param bytes are in the paired data file.
            remember_input(inputs, &header)?;
            remember_input(inputs, &header.with_extension("bdt"))?;
        }
    }
    Ok(())
}

/// Keep all backing files, even when the project overrides only one of the game's binders.
/// Resolve names outside the project lock as the folders can be on a network drive.
fn protect_inputs<'a>(
    inputs: &mut Vec<PathBuf>,
    files: &dyn FileSystem,
    paths: impl IntoIterator<Item = &'a VfsPath>,
) -> Result<()> {
    for path in paths {
        if let Some(source) = files.source(path) {
            remember_source(inputs, source)?;
        }
    }
    Ok(())
}

/// Shared by the direct and full mod tools. Deduplicate sources while retaining the user's precedence.
pub fn analyse(
    cx: &TaskContext,
    sources: &[Source],
    include_project: bool,
    auto_upgrade: bool,
    strategy: Strategy,
) -> Result<Analysis> {
    let (base, context, own, files, vanilla_paths, own_params) = cx.read(|project| {
        let model = project.parts.get::<ProjectModel>()?;
        let own = model.descriptor.project_guid.clone();
        let banks = project.parts.get::<ParamBanks>()?;
        // A game that only exports JSON patches can't overwrite a param binder with a regulation.
        let paths = |bank: &Bank| {
            if supports_files(model.descriptor.project_type) {
                bank.source_paths()
            } else {
                HashSet::new()
            }
        };
        Ok((
            Base::of(project)?,
            Context::of(project)?,
            own,
            model.files.clone(),
            paths(&banks.vanilla),
            include_project.then(|| (params_of(&banks.primary), paths(&banks.primary))),
        ))
    })?;
    let words = &base.words;
    let mut seen_files = HashSet::new();
    let mut seen_projects = HashSet::new();
    let mut names = HashMap::new();
    let mut inputs = Vec::new();
    protect_inputs(&mut inputs, files.vanilla(), &vanilla_paths)?;
    let own_params = if let Some((params, paths)) = own_params {
        protect_inputs(&mut inputs, files.fs(), &paths)?;
        Some(params)
    } else {
        None
    };
    let mut specs = Vec::new();
    for source in sources {
        match source {
            Source::File { path: text } if !text.trim().is_empty() => {
                if !supports_files(base.game) {
                    return Err(AppError::unsupported(
                        words.format("PARAM_AutoMerge_Error_Direct_Merge_Not_Supported", &[&base.game.to_string()]),
                    ));
                }
                let path = path(text);
                let real = remember_input(&mut inputs, &path)?;
                // Resolve aliases but keep distinct source folders, even if they differ only
                // in case or their copies of regulation.bin are hard links to the same file.
                let parent = real.parent().ok_or_else(|| AppError::invalid("Expected a regulation file"))?;
                let identity = |p: &Path| FileIdentity::at(p, &p.metadata().in_file(p)?).in_file(p);
                let name = real.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
                if !seen_files.insert((identity(parent)?, name, identity(&real)?)) {
                    continue;
                }
                let file = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
                *names.entry(file).or_insert(0) += 1;
            }
            Source::Project { guid } if *guid != own && !guid.is_empty() && seen_projects.insert(guid) => {}
            _ => continue,
        }
        specs.push(source);
    }
    let total = specs.len() + usize::from(include_project);
    if total < 2 {
        return Err(AppError::invalid(words.get(if include_project {
            "PARAM_AutoMerge_Error_Select_One_Regulation"
        } else {
            "PARAM_AutoMerge_Error_Select_Two_Regulations"
        })));
    }
    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    let mut info = Vec::new();
    for (i, source) in own_params.into_iter().map(Ok).chain(specs.into_iter().map(Err)).enumerate() {
        cx.progress(i, total + 1)?;
        let (name, version_number, params) = match source {
            Ok((v, params)) => (words.get("PARAM_DirectMerge_Project_Source").to_owned(), v, params),
            Err(Source::Project { guid }) => {
                let model = other_project(cx, guid)?;
                // Preserve the selected regulation name even if it moves while the other binders are being read.
                if supports_files(base.game) {
                    let path = VfsPath::new(regulation_path(base.game))?;
                    protect_inputs(&mut inputs, model.files.fs(), [&path])?;
                }
                let name = model.descriptor.project_name.clone();
                cx.message(&name);
                let (bank, notes) = read_other(cx, &name, &model.files)?;
                if supports_files(base.game) {
                    protect_inputs(&mut inputs, model.files.fs(), &bank.source_paths())?;
                }
                warnings.extend(notes.into_iter().map(|note| note.message));
                let (v, params) = params_of(&bank);
                (name, v, params)
            }
            Err(Source::File { path: text }) => {
                let path = path(text);
                let mut name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                if names[&name.to_lowercase()] > 1 {
                    let parent = path.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy();
                    name = format!("{parent}/{name}");
                }
                cx.message(&name);
                let regulation = read_regulation(&std::fs::read(&path).in_file(&path)?, &context)?;
                warnings.extend(regulation.warnings);
                (name, regulation.version, regulation.params)
            }
        };
        let n = params.len();
        if n == 0 {
            return Err(AppError::invalid(format!("{name} has no readable params")));
        }
        let part = cx.part(i as f32 / (total + 1) as f32, (i + 1) as f32 / (total + 1) as f32);
        let patch = delta(&part, &base, &name, version_number, params, auto_upgrade, &mut warnings)?;
        info.push(SourceInfo {
            name: name.clone(),
            original_version: version(version_number),
            upgraded: version_number != base.version,
            params: n,
            changed: patch.params.len(),
        });
        entries.push((name, patch));
    }
    cx.message(words.get("PARAM_DirectMerge_Progress_Merge"));
    cx.progress(total, total + 1)?;
    let plan = base.analyse(entries, strategy)?;
    inputs.sort();
    inputs.dedup();
    Ok(Analysis { plan, sources: info, warnings, inputs })
}

/// Apply the same operations the undoable importer uses, with temporary row IDs. Retain uninterpreted
/// bytes and row names of unedited rows. This never mutates a live document.
fn apply(name: &str, param: Param, delta: &ParamDelta, is_table: bool, words: &Localization) -> Result<Option<Param>> {
    let doc = ParamDoc::detached(name, param)?;
    let modified = HashSet::new();
    let target = ImportTarget { doc: &doc, vanilla: Some(doc.param()), is_table, modified: &modified };
    let change = import_merged(&target, delta, words)?;
    if change.is_empty() {
        return Ok(None);
    }
    let mut result = Param::new_like(doc.param());
    let mut replacements: HashMap<_, _> =
        change.changed.into_iter().map(|(id, data, name)| (id, (data, name))).collect();
    let deleted: HashSet<_> = change.removed.into_iter().collect();
    let mut added = change.added.into_iter().peekable();
    for (index, uid) in doc.rows().iter().enumerate() {
        if deleted.contains(uid) {
            continue;
        }
        while added.peek().is_some_and(|(pos, _)| *pos == result.rows().len()) {
            if let Some((_, row)) = added.next() {
                result.add_row(row)?
            }
        }
        let mut row = doc.param().copy_row(index)?;
        if let Some((data, name)) = replacements.remove(uid) {
            row.data = data;
            row.name = name
        }
        result.add_row(row)?;
    }
    for (index, row) in added {
        if index != result.rows().len() {
            return Err(AppError::internal("Invalid row order in merge"));
        }
        result.add_row(row)?;
    }
    Ok(Some(result))
}

/// Build on the game's unmodified regulation. Never serialize the loaded project bank into an export.
pub fn build(cx: &TaskContext, patch: &DeltaPatch) -> Result<Vec<u8>> {
    let (context, files, tables, version, revision) = cx.read(|project| {
        let banks = project.parts.get::<ParamBanks>()?;
        Ok((
            Context::of(project)?,
            project.parts.get::<ProjectModel>()?.files.clone(),
            project.parts.get::<crate::assets::ParamAssets>()?.table_params.clone(),
            banks.primary.version(),
            banks.vanilla.regulation_revision,
        ))
    })?;
    if !supports_files(context.game) {
        return Err(AppError::unsupported("No regulation for this game"));
    }
    let game = containers_game(context.game)?;
    let path = regulation_path(context.game);
    let bytes = files.vanilla().try_read(&VfsPath::new(path)?)?.ok_or_else(|| {
        AppError::not_found(context.words.format("PARAM_AutoMerge_Error_Current_Vanilla_Reg_Not_Found", &[&path]))
    })?;
    let (mut binder, compression) = decrypt_regulation(&bytes, game, &context.options)?;
    if parse_integer::<u64>(&binder.version).ok() != Some(version)
        || patch.param_version != version
        || context.game as i32 != patch.project_type
    {
        return Err(AppError::conflict("The merge and the current game regulation have different versions"));
    }
    if revision != Some(regulation_revision(&binder)) {
        return Err(AppError::conflict(
            "The game's regulation changed since the Param Editor loaded it. Reload the project and analyse the merge again.",
        ));
    }
    let mut params: HashMap<_, _> = patch.params.iter().map(|delta| (delta.name.as_str(), delta)).collect();
    for file in &mut binder.files {
        cx.check()?;
        let Some(name) = file.name.as_deref().and_then(param_name) else { continue };
        let Some(delta) = params.remove(name) else { continue };
        let original = Param::from_bytes_with(&file.bytes, context.options.ignore_asserts)?.param_type;
        let parsed = context.read_param(name, &file.bytes, version).map_err(AppError::invalid)?;
        if let Some(mut param) = apply(name, parsed, delta, tables.contains(name), &context.words)? {
            param.param_type = original;
            file.bytes = param.to_bytes()?;
        }
    }
    if !params.is_empty() {
        let mut missing: Vec<_> = params.into_keys().collect();
        missing.sort();
        return Err(AppError::invalid(format!("Params missing from the regulation: {}", missing.join(", "))));
    }
    Ok(encrypt_regulation(&binder, compression, game, Some([0; 16]))?)
}

pub(super) fn check_output(
    project: Option<&Project>,
    include_project: bool,
    words: &Localization,
    inputs: &[PathBuf],
    output: &Target,
) -> Result<()> {
    // C# protects the source names case-insensitively, even when the
    // destination does not exist. Also check redirected parent folders.
    let key = |path: &Path| sb_io::encoding::to_lower_invariant(&path.to_string_lossy());
    let selected = key(&output.selected);
    let resolved = key(&output.resolved);
    let collision = || AppError::invalid(words.get("PARAM_Merge_Input_Collision"));
    let guard = |input: &Path| {
        let name = key(input);
        if name == selected || name == resolved || input.canonicalize().is_ok_and(|path| key(&path) == resolved) {
            return Err(collision());
        }
        Ok(())
    };
    for input in inputs {
        guard(input)?;
    }
    if let Some(project) = project {
        let model = project.parts.get::<ProjectModel>()?;
        let path = VfsPath::new(regulation_path(model.descriptor.project_type))?;
        if let Some(FileSource::GameFolder(path)) = model.files.game_folder().source(&path) {
            guard(&std::path::absolute(&path).in_file(&path)?)?;
        }
        if supports_files(model.descriptor.project_type) {
            let banks = project.parts.get::<ParamBanks>()?;
            let mut current = Vec::new();
            // A regulation built from delta patches uses the game's bank too.
            protect_inputs(&mut current, model.files.vanilla(), &banks.vanilla.source_paths())?;
            // Saving can create an override without advancing the document versions checked by the merge.
            if include_project {
                protect_inputs(&mut current, model.files.project(), &banks.primary.source_paths())?;
            }
            for file in current {
                if !inputs.contains(&file) {
                    guard(&file)?;
                }
            }
        }
    }
    Ok(())
}

#[test]
fn a_game_archive_protects_both_the_header_and_the_data_file() {
    use std::fs;
    let folder = std::env::temp_dir().join(format!("param-merge-archive-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    let header = folder.join("Data0.bhd");
    let payload = folder.join("Data0.bdt");
    fs::write(&header, b"index").unwrap();
    fs::write(&payload, b"data").unwrap();
    let mut inputs = Vec::new();
    remember_source(&mut inputs, FileSource::Archive(header.clone())).unwrap();
    let words = Localization::default();
    let check = |name: &Path| check_output(None, false, &words, &inputs, &Target::at(name, &words)?);
    check(&folder.join("merged.bdt")).unwrap();
    for path in [header, payload] {
        assert_eq!(check(&path).unwrap_err().code, sb_contract::ErrorCode::Invalid);
    }
    fs::remove_dir_all(folder).unwrap();
}
