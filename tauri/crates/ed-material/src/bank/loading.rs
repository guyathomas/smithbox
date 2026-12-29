//! Loading, unloading, and the editor as the host knows it.

use std::sync::Arc;

use rayon::prelude::*;
use sb_contract::{
    AppError, Availability, Descriptor, DocId, Editor, Project, Result, SaveReport, SaveScope, TaskContext, UnsavedFile,
};
use sb_edit::{wait_for_saves, DocKey, Edit, UnsavedRule};
use sb_project::project_model::FileKind;
use sb_project::project_model::{self, ProjectModel};
use sb_project::vfs::{FileSystem, Source, Text, VfsPath};
use sb_resources::material_definitions::shader_table;
use sb_settings::{Localization, Settings};

use super::binder::{Binder, Content};
use super::saving::pending_files;
use super::vanilla::VanillaMaterials;
use super::{load_order, text_of, MaterialBank, EDITOR};
use crate::analysis::LastSearches;
use crate::containers::Containers;
use crate::edit::{navigate, reveal, MaterialViews};
use crate::material::{Material, MaterialSource, Templates};
use crate::props::MaterialMeta;
use crate::scans::{MaterialUsage, TextureIndex, TexturePreviews};

/// A binder to read.
struct Wanted {
    source: MaterialSource,
    path: VfsPath,
    name: String,
}

/// What binders are read with.
struct Reading<'a> {
    containers: Containers,
    text: &'a Text,
    cx: &'a TaskContext,
}

/// Reads the materials of the project and the game. What can't be read is in the log. A second call replaces everything,
/// also what is unsaved.
pub fn load(cx: &TaskContext) -> Result<()> {
    while !load_unless_saved(cx)? {}
    cx.progress(3, 3)
}

/// Which binders are open, and how many times each was saved.
fn saves(project: &Project) -> (u64, Vec<(DocId, u32)>) {
    let bank = project.parts.get::<MaterialBank>();
    let revision = project.parts.get::<super::refresh::Revision>().map_or(0, |r| r.0);
    (revision, bank.into_iter().flat_map(|bank| bank.binders()).map(|binder| (binder.doc, binder.saves())).collect())
}

/// `false` when the open materials were saved meanwhile. What was read can be older than that, and the next save would write
/// it over what the user saved.
fn load_unless_saved(cx: &TaskContext) -> Result<bool> {
    wait_for_saves(cx)?;
    let (model, settings, text, before) = cx.read(|project| {
        let shared = &project.shared;
        let model = project.parts.get::<ProjectModel>()?.clone();
        Ok((model, shared.get::<Settings>(), text_of(shared.get::<Localization>()), saves(project)))
    })?;
    let game = model.descriptor.project_type;
    let containers = Containers::new(game, &settings)?;
    let reading = Reading { containers, text: &text, cx };

    let mut wanted: Vec<_> = [(MaterialSource::Mtd, FileKind::Mtds), (MaterialSource::Matbin, FileKind::Matbins)]
        .into_iter()
        .flat_map(|(source, kind)| model.locator.list(kind).iter().map(move |entry| (source, entry)))
        .map(|(source, entry)| Wanted { source, path: entry.path.clone(), name: entry.name.clone() })
        .collect();
    wanted.sort_by_cached_key(|wanted| (wanted.source, load_order(wanted.path.as_str())));

    let (fs, vanilla) = (model.files.fs(), model.files.vanilla());
    let read: Vec<_> = wanted
        .par_iter()
        .map(|wanted| {
            let mut own = reading.read(wanted, fs)?;
            // Without a file of the project both are the same
            let is_own = matches!(fs.source(&wanted.path), Some(Source::Project(_)));
            let vanilla = match is_own && vanilla.exists(&wanted.path) {
                true => reading.read(wanted, vanilla)?,
                false => own.clone().filter(|_| !is_own),
            };
            own.iter_mut().for_each(|own| own.is_own = is_own);
            Ok((own, vanilla))
        })
        .collect::<Result<_>>()?;
    let (binders, vanilla): (Vec<_>, Vec<_>) = read.into_iter().unzip();
    let binders: Vec<_> = binders.into_iter().flatten().collect();
    let mut vanilla: Vec<_> = vanilla.into_iter().flatten().collect();
    vanilla.par_iter_mut().for_each(|vanilla| {
        if let Some(own) = binders.iter().find(|own| own.path == vanilla.path && own.source == vanilla.source) {
            vanilla.share(own);
        }
    });
    cx.progress(2, 3)?;
    // Read here once, so that no command has to
    shader_table(game);

    let templates = Templates::new(binders.iter().flat_map(|binder| binder.files()).filter_map(|file| file.material()));
    let (meta, usage, textures) =
        (MaterialMeta::load(&text), MaterialUsage::load(&model, &text), TextureIndex::load(&model, &text));
    let mut read = Some((MaterialBank::new(game, binders), VanillaMaterials::new(&vanilla)));
    cx.edit(|project| {
        if project.is_saving() || saves(project) != before {
            return Ok(false);
        }
        let (mut bank, vanilla) = read.take().ok_or_else(|| AppError::internal("Materials were loaded twice"))?;
        let views = project.parts.remove::<MaterialViews>();
        let old = close(project)?;
        for binder in &mut bank.binders {
            let doc = project.open_doc(DocKey::new(EDITOR, binder.path.relative()), UnsavedRule::Differs)?;
            let count = u32::try_from(binder.files().len()).map_err(|error| AppError::internal(error.to_string()))?;
            binder.set_ids(doc, project.ids(count));
        }
        let views = match (views, &old) {
            (Some(views), Some(old)) => views.moved(old, &bank),
            _ => MaterialViews::new(&bank),
        };
        project.parts.insert(bank);
        project.parts.insert(vanilla);
        project.parts.insert(views);
        project.parts.insert(templates);
        project.parts.insert(meta);
        project.parts.insert(usage);
        project.parts.insert(textures);
        project.parts.insert(TexturePreviews::default());
        project.parts.insert(LastSearches::default());
        MaterialViews::announce(project);
        Ok(true)
    })
}

impl Reading<'_> {
    /// `None` for one that is missing or can't be read. That is in the log.
    fn read(&self, wanted: &Wanted, fs: &dyn FileSystem) -> Result<Option<Binder>> {
        self.cx.check()?;
        let path = wanted.path.as_str();
        let data = match fs.try_read(&wanted.path) {
            Ok(Some(data)) => data,
            Ok(None) => {
                tracing::error!("{}", (self.text)("MAT_Data_Log_Failed_to_Find_File", &[path]));
                return Ok(None);
            }
            Err(error) => {
                tracing::error!("{}: {error}", (self.text)("MAT_Data_Log_Failed_to_Read_File", &[path]));
                return Ok(None);
            }
        };
        let is_old = wanted.source == MaterialSource::Mtd && self.containers.are_old();
        let mut binder = match self.containers.read(&data, is_old) {
            Ok((binder, _)) => binder,
            Err(error) => {
                tracing::error!("{}: {error}", (self.text)("MAT_Data_Log_Failed_to_Read_File", &[path]));
                return Ok(None);
            }
        };
        drop(data);
        let files = std::mem::take(binder.files_mut());
        let files = files.into_par_iter().map(|file| {
            let key: Arc<str> = file.name.unwrap_or_default().into();
            let content = self.content(wanted.source, &key, &file.bytes);
            (key, content)
        });
        Ok(Some(Binder::new(wanted.source, wanted.path.clone(), wanted.name.clone(), files.collect())))
    }

    /// One unreadable file must not hide the others.
    fn content(&self, source: MaterialSource, key: &str, bytes: &[u8]) -> Content {
        if !key.contains(source.extension()) {
            return Content::Other;
        }
        match Material::read(source, bytes) {
            Ok(material) => Content::Material(Arc::new(material)),
            Err(error) => {
                let message = match source {
                    MaterialSource::Mtd => "MAT_Data_Log_Failed_to_Read_MTD",
                    MaterialSource::Matbin => "MAT_Data_Log_Failed_to_Read_MATBIN",
                };
                tracing::error!("{}: {error}", (self.text)(message, &[key]));
                Content::Unreadable
            }
        }
    }
}

/// Closes the materials with all that is unsaved in them, and the views. Undo steps that touched them are dropped.
pub fn unload(project: &mut Project) -> Result<()> {
    close(project)?;
    project.parts.remove::<MaterialViews>();
    Ok(())
}

fn close(project: &mut Project) -> Result<Option<MaterialBank>> {
    sb_core::merge::editor::unload::<crate::merge::Materials>(project);
    let bank = project.parts.get::<MaterialBank>();
    let open: Vec<_> = bank.into_iter().flat_map(|bank| bank.binders()).map(|binder| binder.doc).collect();
    for doc in open {
        project.close_doc(doc)?;
    }
    project.parts.remove::<VanillaMaterials>();
    project.parts.remove::<Templates>();
    project.parts.remove::<MaterialMeta>();
    project.parts.remove::<MaterialUsage>();
    project.parts.remove::<TextureIndex>();
    project.parts.remove::<TexturePreviews>();
    project.parts.remove::<LastSearches>();
    project.parts.remove::<sb_resources::material_definitions::MaterialPreview>();
    Ok(project.parts.remove::<MaterialBank>())
}

/// The Material Editor.
pub struct MaterialEditor;

impl Editor for MaterialEditor {
    fn id(&self) -> &'static str {
        EDITOR
    }

    fn available(&self, descriptor: &Descriptor) -> Availability {
        project_model::available(EDITOR, descriptor)
    }

    fn load(&self, cx: &TaskContext) -> Result<()> {
        load(cx)
    }

    fn unload(&self, project: &mut Project) {
        if let Err(error) = unload(project) {
            tracing::error!("The materials weren't closed: {error}");
        }
    }

    /// The materials that changed, or their binder when files were only removed (`MaterialBank.GetDirtyFiles`).
    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let Ok(bank) = project.parts.get::<MaterialBank>() else { return Vec::new() };
        let words = project.shared.get::<Localization>();
        let mut unsaved = Vec::new();
        for (doc, _) in project.documents().unsaved(EDITOR) {
            let Some(binder) = bank.binder(doc) else { continue };
            let before = unsaved.len();
            let mut add = |what: &str| {
                let name = format!("{} : {what}", binder.path.as_str());
                unsaved.push(UnsavedFile { editor: EDITOR.to_owned(), name, doc: Some(doc) });
            };
            binder.files().iter().filter(|file| file.is_modified()).for_each(|file| add(&file.key));
            if before == unsaved.len() {
                unsaved.push(UnsavedFile {
                    editor: EDITOR.to_owned(),
                    name: format!("{} : {}", binder.path.as_str(), words.get("MAT_Data_Binder_Structure_Changed")),
                    doc: Some(doc),
                });
            }
        }
        unsaved.sort_by(|a, b| project_model::names::culture_order(&a.name, &b.name));
        unsaved
    }

    fn save(&self, cx: &TaskContext, scope: SaveScope) -> Result<SaveReport> {
        sb_edit::save(cx, |project| pending_files(project, scope))
    }

    fn mark_unsaved(&self, project: &mut Project) {
        let Ok(bank) = project.parts.get::<MaterialBank>() else { return };
        let docs: Vec<_> = bank.binders().iter().map(|binder| binder.doc).collect();
        docs.into_iter().for_each(|doc| project.mark_unsaved(doc));
    }

    fn reveal(&self, project: &mut Project, view: u32, objects: &[u32]) {
        reveal(project, view, objects);
    }

    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        navigate(project, command)
    }
}
