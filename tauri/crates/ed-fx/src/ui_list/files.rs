//! Effects as files outside of the project (`FxEffectListDialogs.cs`).

use sb_contract::{AppError, Changes, DocId, InFile, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_fxmodel::fx_model::FxEffect;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use ts_rs::TS;

use super::effects::{add_effect, Contents};
use super::views::FxViews;
use crate::core::{FxBank, FxEntry, ResourceList};
use crate::edits::{text_of, FxChange, FxStep};

pub(super) fn register(r: &mut Registry) {
    r.task("fx/effects/export", |cx, args: Export| export(&cx, &args));
    r.task("fx/import/read", |cx, args: ReadFxFile| read_import(&cx, args.view, &args.path));
    r.task("fx/import/run", |cx, args: Import| import(&cx, &args));
}

/// Writes effects as they are now as files of the game.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ExportFx")]
pub struct Export {
    pub view: u32,
    /// In the list. If the view shows another version of one, that is written.
    pub docs: Vec<DocId>,
    /// A file for one effect, else a folder.
    pub path: String,
    pub is_folder: bool,
}

/// Gives the number of files that were written. One that can't be written is in the log, and doesn't stop the others.
pub fn export(cx: &TaskContext, args: &Export) -> Result<usize> {
    let (sources, extension, text) = cx.read(|project| {
        let bank = project.parts.get::<FxBank>()?;
        let source = |doc: &DocId| {
            let doc = FxViews::version_in(project, args.view, *doc)?;
            Ok((bank.entry(doc)?.stem().to_owned(), bank.source(doc)?))
        };
        let sources: Vec<_> = args.docs.iter().map(source).collect::<Result<_>>()?;
        Ok((sources, bank.format().extension(), text_of(project)))
    })?;
    let (mut written, mut last) = (0, None);
    for (done, (stem, source)) in sources.iter().enumerate() {
        cx.progress(done, sources.len())?;
        let path = match args.is_folder {
            true => format!("{}{}", Path::new(&args.path).join(stem).display(), extension),
            false if crate::core::has_extension(&args.path, extension) => args.path.clone(),
            false => format!("{}{extension}", args.path),
        };
        match source.to_bytes().and_then(|bytes| std::fs::write(&path, bytes).in_file(&path)) {
            Ok(()) => {
                tracing::info!("{}", text("FX_EffectList_Export_Done", &[stem, &path]));
                written += 1;
            }
            Err(error) => {
                let message = text("FX_EffectList_Export_Failed", &[stem, &path]);
                tracing::error!("{message} {error}");
                last = Some(AppError { message, ..error.clone().with_details(error.message) });
            }
        }
    }
    match last.filter(|_| written == 0) {
        Some(error) => return Err(error),
        None if args.is_folder => {
            tracing::info!("{}", text("FX_EffectList_Export_Done_Many", &[&written.to_string(), &args.path]));
        }
        None => {}
    }
    Ok(written)
}

#[derive(Debug, Clone, Deserialize, TS)]
struct ReadFxFile {
    view: u32,
    path: String,
}

/// What the dialog of an import begins with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxImportInfo")]
pub struct ImportInfo {
    /// The name of the file.
    pub name: String,
    /// That in the name of the file, else that inside; for a new effect the next free one.
    pub id: i32,
    /// Whether there is an effect with the id, whose contents the file can replace.
    pub exists: bool,
    /// The file is from another game.
    pub warning: Option<String>,
    /// Then it can't be used at all.
    pub is_refused: bool,
    /// The paths of the binders with the selected effect, as a beginning.
    pub binders: Vec<String>,
}

fn read_file(cx: &TaskContext, path: &str) -> Result<FxEffect> {
    let (format, ignore_asserts, text) = cx.read(|project| {
        let ignore_asserts = project.shared.get::<sb_settings::Settings>().program.System_Ignore_Read_Asserts;
        Ok((project.parts.get::<FxBank>()?.format().clone(), ignore_asserts, text_of(project)))
    })?;
    let read = std::fs::read(path).in_file(path).and_then(|bytes| format.read(&bytes, ignore_asserts));
    read.map_err(|error| {
        let message = text("FX_EffectList_Import_Failed", &[path, format.extension()]);
        AppError { message, ..error.clone().with_details(error.message) }
    })
}

/// `f620400` gives 620400.
fn id_in_name(path: &str) -> Option<i32> {
    let stem = Path::new(path).file_stem()?.to_str()?;
    let digits = stem.strip_prefix(['f', 'F'])?;
    digits.parse().ok().filter(|_| digits.bytes().all(|byte| byte.is_ascii_digit()))
}

/// The kind of file, as far as the games differ in it.
fn signature(effect: &FxEffect) -> String {
    match effect {
        FxEffect::Fxr(effect) => format!("FXR {:?}", effect.fxr().version),
        FxEffect::Dlse(effect) => format!("DLSE {:?}", effect.file().format),
        FxEffect::Fxr1(effect) => match (effect.file().version, effect.file().wide) {
            (2, _) => "FXR v2".to_owned(),
            (_, true) => "FXR v1 64-bit".to_owned(),
            (_, false) => "FXR v1 32-bit".to_owned(),
        },
    }
}

pub fn read_import(cx: &TaskContext, view: u32, path: &str) -> Result<ImportInfo> {
    let effect = read_file(cx, path)?;
    let sample = cx.read(|project| {
        let bank = project.parts.get::<FxBank>()?;
        bank.check_indexed()?;
        let open = bank.effects().find(|entry| entry.effect().is_some());
        open.or(bank.effects().next()).map(|entry| bank.source(entry.id())).transpose()
    })?;
    let have = signature(&effect);
    // An effect of the game that can't be read says nothing of the file
    let want = sample.and_then(|sample| sample.read().ok()).map_or_else(|| have.clone(), |sample| signature(&sample));
    cx.read(|project| {
        let (bank, text) = (project.parts.get::<FxBank>()?, text_of(project));
        let is_refused = bank.format().is_ffx() && have != want;
        let key = if is_refused { "FX_EffectList_Import_Format" } else { "FX_EffectList_Import_Version" };
        let id = id_in_name(path).unwrap_or(effect.effect_id());
        let exists = bank.get(id).is_some();
        let near = FxViews::shown(project, view)?.or(bank.effects().next());
        Ok(ImportInfo {
            name: Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned(),
            id: if exists { id } else { bank.free_id(id).unwrap_or(id) },
            exists,
            warning: (have != want).then(|| text(key, &[&have, &want])),
            is_refused,
            binders: near.map(places).unwrap_or_default(),
        })
    })
}

fn places(entry: &FxEntry) -> Vec<String> {
    entry.binders().iter().map(|place| place.path().to_string()).collect()
}

/// Reads an effect from a file: as a new one, or in place of the contents of one that is there.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ImportFx")]
pub struct Import {
    pub view: u32,
    pub path: String,
    pub id: i32,
    /// The effect with the id keeps its binders. If the view shows another version of it, that gets the contents.
    pub replaces: bool,
    /// The paths of those that a new effect goes into.
    pub binders: Vec<String>,
}

pub fn import(cx: &TaskContext, args: &Import) -> Result<Changes> {
    if read_import(cx, args.view, &args.path)?.is_refused {
        return Err(AppError::refused("This game can't play an effect of this kind"));
    }
    let effect = read_file(cx, &args.path)?;
    cx.edit(|project| {
        let changes = match args.replaces {
            true => replace(project, args, effect)?,
            false => {
                // The tables get the commonest record for it
                let contents =
                    Contents { id: args.id, effect, resource_list: ResourceList::default(), record_from: None };
                add_effect(project, args.view, &import_name(project), contents, &args.binders, |_| Ok(Vec::new()))?
            }
        };
        let stem = project.parts.get::<FxBank>()?.stem_for(args.id);
        let name = Path::new(&args.path).file_name().unwrap_or_default().to_string_lossy().into_owned();
        tracing::info!("{}", text_of(project)("FX_EffectList_Import_Done", &[&name, &stem]));
        Ok(changes)
    })
}

fn import_name(project: &Project) -> String {
    let extension = project.parts.get::<FxBank>().map(|bank| bank.format().extension()).unwrap_or_default();
    text_of(project)("FX_EffectList_Import", &[extension])
}

fn replace(project: &mut Project, args: &Import, mut effect: FxEffect) -> Result<Changes> {
    project.take_back()?;
    let bank = project.parts.get::<FxBank>()?;
    let missing = || AppError::not_found(text_of(project)("FX_Jump_Not_Found", &[&bank.stem_for(args.id)]));
    let main = bank.get(args.id).ok_or_else(missing)?.id();
    let doc = FxViews::version_in(project, args.view, main)?;
    effect.set_effect_id(args.id);
    let step = FxStep::new(import_name(project), vec![FxChange::Effect(doc, Arc::new(effect))]);
    let changes = step.run(project, args.view)?;
    FxViews::forget_items(project, doc);
    FxViews::jump(project, args.view, args.id)?;
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_in_the_names_of_files() {
        assert_eq!(id_in_name("/a/f000620400.fxr"), Some(620_400));
        assert_eq!(id_in_name("F0000030.ffx"), Some(30));
        for name in ["effect.fxr", "f12a.fxr", "f.fxr", "f+12.fxr", "12.fxr", "f99999999999.fxr"] {
            assert_eq!(id_in_name(name), None, "{name}");
        }
    }
}
