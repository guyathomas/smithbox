//! GparamMergeSource(s). A transfer of part of a file is overlaid on mine before comparing it.
//! It cannot imply deletion of any item that was not exported.
use std::collections::HashSet;

use indexmap::IndexMap;
use sb_containers::{read_file_with, unwrap_dcx, Bnd4, ReadOptions};
use sb_contract::{AppError, Project, Result, TaskContext};
use sb_core::merge::editor::{Analyse, EditorAnalysis, Extra, Policy};
use sb_core::merge::source::{parts, Source};
use sb_core::merge::MergeFrom;
use sb_project::project_model::{containers_game, read_options, FileEntry, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_scripts::gparam::Gparam;
use sb_settings::{json::decode, Localization, Settings};

use super::{engine, Gparams};
use crate::gparam_core::{files, list, GparamFiles, Reader, ValueType};
use crate::transfer::payload::{Items, Payload};
use crate::ui::GparamViews;

type Analysis = EditorAnalysis<Gparams>;

fn read(bytes: &[u8], name: &str, options: &ReadOptions) -> Result<Gparam> {
    let (data, _) = unwrap_dcx(bytes, options)?;
    if data.starts_with(b"BND4") {
        let (binder, _) = read_file_with::<Bnd4>(&data, options)?;
        let entry = binder
            .files
            .iter()
            .find(|file| {
                let entry = file.name.as_deref().unwrap_or_default();
                parts(entry).0.eq_ignore_ascii_case(name)
            })
            .ok_or_else(|| AppError::not_found(format!("GPARAM missing from binder: {name}")))?;
        Ok(read_file_with(&entry.bytes, options)?.0)
    } else {
        Ok(read_file_with(&data, options)?.0)
    }
}

#[derive(Default)]
struct Picked {
    file: Option<FileEntry>,
    group: Option<String>,
    field: Option<String>,
}

impl Picked {
    fn of(project: &Project, view: u32) -> Result<Self> {
        let view = project.parts.get::<GparamViews>()?.get(view)?;
        let shown = view.shown(project)?;
        Ok(Self {
            file: list(project)?.iter().find(|f| Some(&f.path) == view.file()).cloned(),
            group: shown.group.map(|(_, g)| g.key.clone()),
            field: shown.field.map(|(_, f)| f.key.clone()),
        })
    }
}

fn mine(cx: &TaskContext, reader: &Reader, target: &FileEntry) -> Result<Gparam> {
    let opened = cx.read(|project| {
        let files = project.parts.get::<GparamFiles>()?;
        Ok(files::find_open(project, &target.path).and_then(|id| files.doc(id)).map(|doc| doc.to_gparam()))
    })?;
    opened.map_or_else(|| reader.read(target), Ok)
}

/// Partial transfer envelopes carry keys, but no occurrence numbers. An entire repeated series
/// can be matched by ordinal. A subset is ambiguous and must not silently overwrite the first.
fn overlay_list<T>(dest: &mut Vec<T>, items: Vec<T>, key: impl Fn(&T) -> &str) -> Result<()> {
    let current = engine::slots(dest.iter().enumerate().map(|(i, item)| (key(item), i)));
    let incoming = engine::slots(items.iter().map(|item| (key(item), ())));
    let keys: HashSet<_> = incoming.keys().map(|slot| slot.key.clone()).collect();
    if let Some(slot) = current.keys().find(|slot| keys.contains(&slot.key) && !incoming.contains_key(*slot)) {
        return Err(ambiguous(&slot.key));
    }
    for (slot, item) in incoming.into_keys().zip(items) {
        if let Some(index) = current.get(&slot) {
            dest[*index] = item;
        } else {
            dest.push(item);
        }
    }
    Ok(())
}

fn ambiguous(key: &str) -> AppError {
    AppError::invalid(format!("Repeated GPARAM key {key}: merge a whole file to distinguish its entries"))
}

fn overlay(mine: &Gparam, payload: Payload, pick: &Picked, plan: &mut Analysis) -> Result<(Gparam, bool)> {
    let mut theirs = mine.clone();
    let mut choose = |exported: Option<&str>, selected: Option<&str>, keys: Vec<&str>| -> Result<usize> {
        let find = |wanted: Option<&str>| {
            let mut matches = keys.iter().enumerate().filter(|(_, key)| Some(**key) == wanted);
            let first = matches.next().map(|(i, _)| i);
            if let Some((_, key)) = matches.next() {
                return Err(ambiguous(key));
            }
            Ok(first)
        };
        if let Some(index) = find(exported)? {
            return Ok(index);
        }
        let Some(index) = find(selected)? else {
            return Err(AppError::not_found("Select a matching GPARAM group or field first"));
        };
        plan.notice(format!("Using selected entry {}", keys[index]), "");
        Ok(index)
    };
    match payload.items {
        Items::File(file, _) => return Ok((*file, true)),
        Items::Groups(groups) => overlay_list(&mut theirs.params, groups, |group| &group.key)?,
        part => {
            let group_index = choose(
                payload.source.group.as_deref(),
                pick.group.as_deref(),
                theirs.params.iter().map(|g| g.key.as_str()).collect(),
            )?;
            let group = &mut theirs.params[group_index];
            match part {
                Items::Fields(mut fields) => {
                    for field in &mut fields {
                        field.sync_capacity();
                    }
                    overlay_list(&mut group.fields, fields, |field| &field.key)?;
                }
                Items::Values(ty, rows) => {
                    let field_index = choose(
                        payload.source.field.as_deref(),
                        pick.field.as_deref(),
                        group.fields.iter().map(|f| f.key.as_str()).collect(),
                    )?;
                    let field = &mut group.fields[field_index];
                    let (mine_ty, mut values) = ValueType::from_file(field.values.clone());
                    if mine_ty != ty || rows.iter().any(|row| row.value.value_type() != ty) {
                        return Err(AppError::invalid("Exported values do not match the target field type"));
                    }
                    let mut incoming = IndexMap::<_, Vec<_>>::new();
                    for row in rows {
                        incoming.entry(row.id).or_default().push(row);
                    }
                    for (id, rows) in incoming {
                        let first = values.iter().position(|row| row.id == id).unwrap_or(values.len());
                        values.retain(|row| row.id != id);
                        values.splice(first..first, rows);
                    }
                    field.values = ty.to_file(values.iter());
                    field.sync_capacity();
                }
                _ => unreachable!(),
            }
        }
    }
    Ok((theirs, false))
}

fn transfer_file(files: &[FileEntry], payload: &Payload, pick: &Picked, plan: &mut Analysis) -> Result<FileEntry> {
    if let Some(name) = payload.source.file.as_deref().filter(|name| !name.is_empty()) {
        let candidates: Vec<_> = files.iter().filter(|f| f.name.eq_ignore_ascii_case(name)).collect();
        if let [one] = candidates.as_slice() {
            return Ok((*one).clone());
        }
        if matches!(payload.items, Items::File(..)) {
            return Err(AppError::invalid(format!("Expected one file named {name}, found {}", candidates.len())));
        }
    }
    let file = pick.file.clone().ok_or_else(|| AppError::invalid("Select a GPARAM file for the export"))?;
    plan.notice(format!("Using selected file {}", file.path), "");
    Ok(file)
}

struct Inputs {
    files: Vec<FileEntry>,
    reader: Reader,
    picked: Picked,
    options: ReadOptions,
    game: String,
}

impl Inputs {
    fn new(project: &Project, view: u32) -> Result<Self> {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        Ok(Self {
            files: list(project)?.to_vec(),
            reader: Reader::new(project)?,
            picked: Picked::of(project, view)?,
            options: read_options(containers_game(game)?, &project.shared.get::<Settings>()),
            game: game.to_string(),
        })
    }

    fn analyse(
        &self,
        cx: &TaskContext,
        args: &Analyse,
        source: &Source,
        path: &VfsPath,
        plan: &mut Analysis,
    ) -> Result<()> {
        let bytes = source.bytes(path)?;
        let (name, ext) = parts(path.file_name());
        let (target, ours, incoming, whole) = if ext.eq_ignore_ascii_case("json") {
            let words = cx.shared().get::<Localization>();
            let payload = Payload::parse(&decode(&bytes), &words).map_err(AppError::invalid)?;
            if let Some(game) = payload.game.as_ref().filter(|game| !game.is_empty() && **game != self.game) {
                plan.notice(format!("Exported from {game}, merging into {}", self.game), "");
            }
            let target = transfer_file(&self.files, &payload, &self.picked, plan)?;
            let ours = mine(cx, &self.reader, &target)?;
            let (incoming, whole) = overlay(&ours, payload, &self.picked, plan)?;
            (target, ours, incoming, whole)
        } else {
            let incoming = read(&bytes, name, &self.options)?;
            let target =
                self.files.iter().find(|f| f.name.eq_ignore_ascii_case(name) && f.extension.eq_ignore_ascii_case(ext));
            let Some(target) = target else {
                if source.relative() {
                    plan.extras.push(Extra { path: path.clone(), bytes });
                } else {
                    plan.notice(
                        format!("No matching project file for {name}.{ext}"),
                        "A loose file has no known path inside the project.",
                    );
                }
                return Ok(());
            };
            (target.clone(), mine(cx, &self.reader, target)?, incoming, true)
        };
        let vanilla = self.reader.read_vanilla(&target)?;
        if ours.version != incoming.version {
            plan.notice(
                format!("{}: keeping version {:?}", target.path, ours.version),
                format!("Source version {:?}", incoming.version),
            );
        }
        let items = engine::compare(vanilla.as_ref(), &ours, &incoming, Policy::of(args, whole));
        plan.add(target.path.as_str().to_owned(), target, items);
        Ok(())
    }
}

pub(super) fn analyse(cx: &TaskContext, args: &Analyse) -> Result<Analysis> {
    let inputs = cx.read(|project| Inputs::new(project, args.view))?;
    let loose = matches!(args.from, MergeFrom::File { .. });
    let source = Source::read(cx, &args.from, &["param", "filter"], |path| {
        let (_, ext) = parts(path.key());
        match ext {
            "gparam" | "gparambnd" => loose || path.key().starts_with("/param/"),
            "fltparam" => loose || path.key().starts_with("/filter/"),
            "json" => loose,
            _ => false,
        }
    })?;
    let mut plan = Analysis::new(source.name.clone());
    let mut seen = HashSet::new();
    for (i, path) in source.paths.iter().enumerate() {
        cx.progress(i, source.paths.len())?;
        cx.message(path.as_str());
        if !seen.insert(parts(path.key())) {
            plan.notice(format!("Skipped duplicate file {path}"), "The shallowest matching path takes precedence.");
            continue;
        }
        if let Err(error) = inputs.analyse(cx, args, &source, path, &mut plan) {
            cx.check()?;
            if loose {
                return Err(error);
            }
            plan.problem(path.as_str(), error);
        }
    }
    Ok(plan)
}
