//! Writes models back into their files (`PrepareSave` in `ModelBank.cs`). A binder is read again and only the files of the
//! models are replaced, so that everything else in it stays.

use std::{collections::HashSet, sync::Arc};

use indexmap::IndexMap;
use sb_assets::flver::flver2::Flver2;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, DcxType};
use sb_contract::{AppError, DocId, Project, ProjectType, Result, SaveScope};
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_io::SoulsFile;
use sb_mapfiles::acb::Acb;
use sb_mapfiles::clm2::Clm2;
use sb_mapfiles::edge::Edge;
use sb_mapfiles::grass::Grass;
use sb_mapfiles::hkxpwv::Hkxpwv;
use sb_project::project_model::names::pure_file_name;
use sb_settings::Settings;

use super::binder::{self, is_model, name_of, FileForm, ModelBinder, Reading};
use super::doc::{meshes_were_written, MeshSources, Sidecar, StoredFlver};
use super::flver0::{self, only_flver_file, Flver0Origin};
use super::reading::{has_grass, is_same, Source};
use super::sidecar_index::{SidecarIndex, SidecarKind};
use super::{text, ModelBank, ModelContainer, ModelDoc, ModelViews};

/// Whether a save of only this model writes it. The setting to write a model without edits is for the shown one.
pub fn is_written(project: &Project, doc: &ModelDoc) -> bool {
    let always = project.shared.get::<Settings>().model_editor.ModelEditor_Allow_Unmodified_Save;
    always || project.documents().is_unsaved(doc.id)
}

/// The files of the unsaved models.
pub fn pending_files(project: &Project, scope: SaveScope) -> Result<Vec<PendingFile>> {
    let bank = project.parts.get::<ModelBank>()?;
    let documents = project.documents();
    let is_unsaved = |doc: &&ModelDoc| documents.is_unsaved(doc.id);
    let docs: Vec<&ModelDoc> = match scope {
        SaveScope::All => {
            // Someone who has a model read again gives up what is unsaved in it
            let views = project.parts.get::<ModelViews>()?;
            bank.docs().filter(|doc| is_unsaved(doc) && !views.is_reloading(doc.id)).collect()
        }
        SaveScope::Current { view } => {
            let shown = project.parts.get::<ModelViews>()?.get(view)?;
            if let Some(loading) = shown.loading() {
                return Err(AppError::refused(text(project, "MODEL_Data_Save_While_Loading", &[&loading.name])));
            }
            shown.model().and_then(|model| bank.doc(model)).filter(|doc| is_written(project, doc)).into_iter().collect()
        }
    };
    files_of(project, docs)
}

/// The file of a model, whether or not a view shows it. None when there is nothing to write.
pub fn pending_model(project: &Project, model: DocId) -> Result<Vec<PendingFile>> {
    let doc = project.parts.get::<ModelBank>()?.open(model)?;
    files_of(project, is_written(project, doc).then_some(doc).into_iter().collect())
}

/// A file with several of the models is written once.
fn files_of(project: &Project, docs: Vec<&ModelDoc>) -> Result<Vec<PendingFile>> {
    let bank = project.parts.get::<ModelBank>()?;
    let source = Arc::new(Source::of(project)?);
    let mut by_file: IndexMap<u32, Vec<Model>> = IndexMap::new();
    for doc in docs {
        let container = bank.container(doc.container)?;
        let edited = project.documents().is_unsaved(doc.id);
        by_file.entry(doc.container).or_default().push(Model::new(doc, container, source.game(), edited));
    }
    by_file.keys().for_each(|container| bank.note_save(*container));
    by_file.into_iter().map(|(container, models)| pending_file(&source, bank.container(container)?, models)).collect()
}

fn pending_file(source: &Arc<Source>, container: &ModelContainer, models: Vec<Model>) -> Result<PendingFile> {
    let docs: Vec<_> = models.iter().map(|model| model.id).collect();
    let written: Vec<_> = models.iter().map(Model::written).collect();
    let (source, path, form) = (source.clone(), container.path.clone(), container.form);
    let mut paths = binder::written_paths(&path)?;
    let mut collisions = crate::collision::save::Writes::collect(
        models.iter().filter_map(|m| m.collisions.as_deref().map(|layers| (m.id, layers))),
    )?;
    paths.extend(collisions.paths());
    let write = move |files: &SaveFiles, completed: &mut HashSet<DocId>| match (form, &models[..]) {
        (FileForm::Loose, [model]) => {
            let review = files.files().review_write(std::slice::from_ref(&path))?;
            files.write_reviewed(review, &[(&path, &model.flver_bytes(&source, path.as_str())?)])?;
            model.note_meshes();
            Ok(())
        }
        (FileForm::Loose, _) => Err(AppError::internal("A file that is a model has one")),
        _ => write_binder(&source, files, &path, &models, &mut collisions, completed),
    };
    Ok(PendingFile::group(container.path.relative().to_owned(), docs, paths, write).on_saved_documents(
        move |project, docs| {
            let saved = docs.iter().copied().collect::<HashSet<_>>();
            for model in written {
                if saved.contains(&model.id) {
                    model.note(project);
                }
            }
        },
    ))
}

/// A model as it was when the save began.
struct Model {
    id: DocId,
    container: u32,
    name: String,
    flver: Arc<Flver2>,
    stored_flver: StoredFlver,
    write_flver: bool,
    origin: Option<Arc<Flver0Origin>>,
    compression: DcxType,
    file: Option<String>,
    meshes: Vec<u32>,
    mesh_sources: MeshSources,
    clm2: Option<Sidecar<Clm2>>,
    hkxpwv: Option<Sidecar<Hkxpwv>>,
    edge: Option<Sidecar<Edge>>,
    grass: Option<Sidecar<Grass>>,
    acb: Option<Sidecar<Acb>>,
    collisions: Option<Arc<crate::collision::files::Files>>,
}

impl Model {
    fn new(doc: &ModelDoc, container: &ModelContainer, game: ProjectType, edited: bool) -> Self {
        // One that was made here is only for some files, as the game doesn't look for it in others
        let edge = doc.edge().filter(|edge| !edge.is_new() || can_have_edge(container, game));
        let grass = doc.grass().filter(|grass| !grass.is_new() || can_have_grass(container, game));
        // Sidecar and collision edits share the model's dirty flag.
        // Re-encoding an unchanged FLVER would overwrite newer file bytes
        // and, for an external layer, copy the entire GEOMBND. An explicit
        // "save unmodified" still publishes the requested model.
        let attached = doc.collision_files.is_some()
            || doc.clm2().is_some_and(Sidecar::is_changed)
            || doc.hkxpwv().is_some_and(Sidecar::is_changed)
            || doc.acb().is_some_and(Sidecar::is_changed)
            || edge.is_some_and(Sidecar::is_changed)
            || grass.is_some_and(Sidecar::is_changed);
        let write_flver = !edited || !attached || !doc.stored_flver.lock().ptr_eq(&Arc::downgrade(doc.flver()));
        Self {
            id: doc.id,
            container: container.id,
            name: doc.name.clone(),
            flver: doc.flver().clone(),
            stored_flver: doc.stored_flver.clone(),
            write_flver,
            origin: doc.origin.clone(),
            compression: doc.compression,
            file: doc.file.clone(),
            meshes: doc.objects(super::ObjectKind::Mesh).to_vec(),
            mesh_sources: doc.mesh_sources().clone(),
            clm2: doc.clm2().cloned(),
            hkxpwv: doc.hkxpwv().cloned(),
            edge: edge.cloned(),
            grass: grass.cloned(),
            acb: doc.acb().cloned(),
            collisions: doc.collision_files.clone(),
        }
    }

    fn written(&self) -> Written {
        Written {
            id: self.id,
            container: self.container,
            has_edge: self.edge.is_some(),
            has_grass: self.grass.is_some(),
        }
    }

    /// The model is in its file now.
    fn note_meshes(&self) {
        *self.stored_flver.lock() = Arc::downgrade(&self.flver);
        meshes_were_written(&self.mesh_sources, &self.meshes);
    }

    fn flver_bytes(&self, source: &Source, path: &str) -> Result<Vec<u8>> {
        flver0::write(source.game(), &self.flver, self.origin.as_deref(), self.compression)
            .map_err(|error| source.failed("MODEL_Data_Failed_To_Write_FLVER", path, error))
    }
}

/// What to remember of a model once it is written.
struct Written {
    id: DocId,
    container: u32,
    has_edge: bool,
    has_grass: bool,
}

impl Written {
    fn note(self, project: &mut Project) {
        if let Ok(index) = project.parts.get::<SidecarIndex>() {
            // Some may be new in the file
            let edge = self.has_edge.then_some(SidecarKind::Edge);
            let grass = self.has_grass.then_some(SidecarKind::Grass);
            edge.into_iter().chain(grass).for_each(|kind| index.add(self.container, kind));
        }

        if let Err(error) = ModelViews::close_unused(project, self.id) {
            tracing::error!("A model that was saved couldn't be closed: {error}");
        }
    }
}

/// `CanEditEdge`: the game's objects have theirs in the binder. That of a map piece is in the map's.
pub fn can_have_edge(container: &ModelContainer, game: ProjectType) -> bool {
    game == ProjectType::SDT && container.has_end(".objbnd.dcx")
}

/// `CanBuildGrass`.
pub fn can_have_grass(container: &ModelContainer, game: ProjectType) -> bool {
    let is_map_piece = container.has_end(".mapbnd.dcx");
    match game {
        ProjectType::SDT => is_map_piece && container.map.as_deref().is_some_and(|map| !map.is_empty()),
        ProjectType::ER | ProjectType::NR => is_map_piece || container.has_end(".geombnd.dcx"),
        ProjectType::AC6 => container.has_end(".geombnd.dcx"),
        _ => false,
    }
}

/// Keep the first error and publish the entries we could write. Only models
/// with unfinished entries or collision layers remain unsaved.
fn write_binder(
    source: &Source,
    files: &SaveFiles,
    path: &sb_project::vfs::VfsPath,
    models: &[Model],
    collisions: &mut crate::collision::save::Writes,
    completed: &mut HashSet<DocId>,
) -> Result<()> {
    let reading = Reading::new(source.game(), &source.settings)?;
    let (read, review) = ModelBinder::read_for_save(files, path, &reading)
        .map_err(|error| source.failed("MODEL_Data_Failed_To_Read_Binder_File", path.as_str(), error))?;
    let mut binder =
        read.filter(|binder| !binder.files().is_empty()).ok_or_else(|| binder::missing(path, &source.text))?;
    // In the order of the binder, as C# does: what several of them have, such as the EDGE file of an object, is that of the
    // last one
    let mut models: Vec<_> = models.iter().collect();
    models.sort_by_cached_key(|model| {
        binder.files().iter().position(|file| model.file.as_deref() == Some(&name_of(file).to_lowercase()))
    });
    let embedded = collisions.embedded(&reading, binder.files_mut())?;
    let layers = collisions.layers(&reading, files)?;
    let mut entries = Entries {
        files: binder.files_mut(),
        source,
        path: path.as_str(),
        errors: Vec::new(),
        done: Vec::new(),
        count: embedded.len(),
    };
    let mut successful = Vec::new();
    for model in models {
        let before = entries.errors.len();
        entries.put(model, files);
        if entries.errors.len() == before {
            successful.push(model.id);
        }
    }
    let Entries { errors, done, count, .. } = entries;
    if count > 0 {
        binder.write_reviewed(files, path, review)?;
        embedded.into_iter().for_each(crate::collision::save::Note::written);
        done.into_iter().for_each(|note| note());
    }
    let mut layers = layers.into_iter();
    while let Some((owners, layer)) = layers.next() {
        if let Err(error) = layer.write(files) {
            // The main binder is on disk. Only models that need this
            // layer, or one we haven't written yet, must stay unsaved
            // in addition to those with a serialization error above.
            let pending = owners.into_iter().chain(layers.flat_map(|(more, _)| more)).collect::<HashSet<_>>();
            completed.extend(successful.into_iter().filter(|doc| !pending.contains(doc)));
            return Err(error);
        }
    }
    let mut errors = errors.into_iter();
    let Some(first) = errors.next() else { return Ok(()) };
    completed.extend(successful);
    errors.for_each(|error| tracing::error!("{error}"));
    Err(first)
}

/// The files of a binder while models are put into it.
struct Entries<'a, 'm> {
    files: &'a mut Vec<BinderFile>,
    source: &'a Source,
    path: &'a str,
    errors: Vec<AppError>,
    /// What to remember of the models and the files beside them once the binder is written.
    done: Vec<Box<dyn FnOnce() + 'm>>,
    /// How many were replaced or added.
    count: usize,
}

impl<'m> Entries<'_, 'm> {
    fn put(&mut self, model: &'m Model, files: &SaveFiles) {
        let game = self.source.game();
        if model.write_flver {
            self.put_flver(model, files.files().writes_redirected());
        }
        self.put_file(&model.clm2, "CLM2", files);
        self.put_file(&model.hkxpwv, "HKXPWV", files);
        self.put_file(&model.acb, "ACB", files);
        if game == ProjectType::SDT {
            self.put_file(&model.edge, "EDGE", files);
        }
        if has_grass(game) {
            self.put_file(&model.grass, "GRASS", files);
        }
        self.add_edge(model);
        self.add_grass(model);
    }

    /// A normal save falls back to matching basenames or the only model. A recovery
    /// copy must not put a stale model in place of an unrelated one on disk.
    fn put_flver(&mut self, model: &'m Model, recovering: bool) {
        let bytes = match model.flver_bytes(self.source, self.path) {
            Ok(bytes) => bytes,
            Err(error) => return self.errors.push(error),
        };
        let is_named = |file: &&mut BinderFile, name: &str| name_of(file).to_lowercase() == name;
        let mut places: Vec<&mut BinderFile> = match &model.file {
            Some(name) => self.files.iter_mut().filter(|file| is_named(file, name)).collect(),
            None => Vec::new(),
        };
        if recovering && places.len() != 1 {
            let problem = AppError::conflict(format!("No unique entry for model {} in the binder", model.name));
            return self.errors.push(self.source.failed("MODEL_Data_Failed_To_Write_FLVER", self.path, problem));
        }
        if places.is_empty() {
            let has_name = |file: &BinderFile| {
                is_model(&name_of(file).to_lowercase()) && is_same(pure_file_name(name_of(file)), &model.name)
            };
            let only = only_flver_file(self.files).filter(|_| !self.files.iter().any(has_name));
            let is_it = |(index, file): &(usize, &mut BinderFile)| Some(*index) == only || has_name(file);
            places = self.files.iter_mut().enumerate().filter(is_it).map(|(_, file)| file).collect();
        }
        if places.is_empty() {
            let gone = AppError::not_found(format!("The model {} isn't in the file anymore", model.name));
            return self.errors.push(self.source.failed("MODEL_Data_Failed_To_Write_FLVER", self.path, gone));
        }
        for file in places {
            tracing::info!("{}", (self.source.text)("MODEL_Data_Write_FLVER_Log", &[name_of(file)]));
            file.bytes.clone_from(&bytes);
            self.count += 1;
        }
        self.done.push(Box::new(|| model.note_meshes()));
    }

    /// A file goes back to where it was read from: a binder can have those of several models, which are told apart only by
    /// that. One without edits stays as it is. Two models of an object of Sekiro share an EDGE file, and in C# the edits of
    /// the first are lost to the second, which writes what it once read.
    fn put_file<T: SoulsFile>(&mut self, file: &'m Option<Sidecar<T>>, kind: &str, files: &SaveFiles) {
        let Some((sidecar, name)) = file.as_ref().and_then(|file| Some((file, file.file()?))) else { return };
        let key = format!("MODEL_Data_Failed_To_Write_{kind}");
        let bytes = sidecar.is_changed().then(|| sidecar.bytes()).transpose();
        let bytes = match bytes {
            Ok(bytes) => bytes,
            Err(error) => return self.errors.push(self.source.failed(&key, &name, error)),
        };
        let matches = |file: &BinderFile| name_of(file).to_lowercase() == name;
        if bytes.is_some()
            && files.files().writes_redirected()
            && self.files.iter().filter(|file| matches(file)).nth(1).is_some()
        {
            let problem = AppError::conflict(format!("More than one {kind} file named {name} in the binder"));
            return self.errors.push(self.source.failed(&key, &name, problem));
        }
        let places = self.files.iter_mut().filter(|file| matches(file));
        let mut is_there = false;
        for place in places {
            is_there = true;
            if let Some(bytes) = &bytes {
                place.bytes.clone_from(bytes);
                self.count += 1;
            }
        }
        if is_there && bytes.is_some() {
            tracing::info!("{}", (self.source.text)(&format!("MODEL_Data_Write_{kind}_Log"), &[&name]));
            self.done.push(Box::new(|| sidecar.note_stored()));
        } else if !is_there && bytes.is_some() {
            let gone = AppError::not_found(format!("The {kind} file {name} is no longer in the binder"));
            self.errors.push(self.source.failed(&key, &name, gone));
        } else if !is_there {
            // An unchanged file removed by another tool need not block a save.
            files.warn((self.source.text)(&key, &[&name]));
        }
    }

    /// A new EDGE file of an object, as the game's have theirs (`EdgeAuthoring.ObjectDefaults.AddToBinder`): beside the
    /// model, with the first free ID from 1300.
    fn add_edge(&mut self, model: &'m Model) {
        let Some(edge) = model.edge.as_ref().filter(|edge| edge.is_new()) else { return };
        let added = edge.bytes().and_then(|bytes| {
            let number = object_number(&model.name).ok_or_else(|| AppError::invalid("The object has no number"))?;
            let folder = self.model_file(&model.name).or(self.model_file("")).map_or("", |file| folder(name_of(file)));
            let name = format!("{folder}e{number:06}.edge");
            if let Some(file) = self.files.iter_mut().find(|file| is_same(name_of(file), &name)) {
                file.bytes = bytes;
                return Ok(name_of(file).to_owned());
            }
            let mut id = 1300;
            while self.files.iter().any(|file| file.id == id) {
                id += 1;
            }
            self.files.push(new_file(id, name.clone(), bytes));
            self.files.sort_by_key(|file| file.id);
            Ok(name)
        });
        self.note_added(added, edge, "EDGE");
    }

    /// A new GRASS file (`GrassBuilder.AddToBinder`): beside the model, with its ID and 1000.
    fn add_grass(&mut self, model: &'m Model) {
        let Some(grass) = model.grass.as_ref().filter(|grass| grass.is_new()) else { return };
        // One that was put there outside of the program stays
        if self.files.iter().any(|file| name_of(file).to_lowercase().ends_with(".grass")) {
            let message = (self.source.text)("MODEL_Data_Grass_Already_In_Binder", &[self.path]);
            return self.errors.push(AppError::refused(message));
        }
        let added = grass.bytes().and_then(|bytes| {
            let beside = self.model_file(&model.name).filter(|_| !model.name.is_empty());
            let beside = beside.ok_or_else(|| AppError::not_found("The model isn't in the file"))?;
            let stem = &name_of(beside)[..name_of(beside).len() - ".flver".len()];
            let id = beside.id.checked_add(1000).ok_or_else(|| AppError::invalid("Grass binder ID overflow"))?;
            let file = new_file(id, format!("{stem}.grass"), bytes);
            let name = name_of(&file).to_owned();
            let at = self.files.iter().position(|other| other.id > file.id).unwrap_or(self.files.len());
            self.files.insert(at, file);
            Ok(name)
        });
        self.note_added(added, grass, "GRASS");
    }

    fn note_added<T>(&mut self, added: Result<String>, sidecar: &'m Sidecar<T>, kind: &str) {
        match added {
            Ok(name) => {
                tracing::info!("{}", (self.source.text)(&format!("MODEL_Data_Write_{kind}_Log"), &[&name]));
                self.done.push(Box::new(move || sidecar.note_added(name.to_lowercase())));
                self.count += 1;
            }
            Err(error) => {
                self.errors.push(self.source.failed(&format!("MODEL_Data_Failed_To_Write_{kind}"), self.path, error))
            }
        }
    }

    /// The first `.flver` file of a model, or of any with an empty name.
    fn model_file(&self, model: &str) -> Option<&BinderFile> {
        let is_it = |file: &&BinderFile| {
            let name = name_of(file);
            let stem = name[folder(name).len()..].split('.').next().unwrap_or_default();
            name.to_lowercase().ends_with(".flver") && (model.is_empty() || is_same(stem, model))
        };
        self.files.iter().find(is_it)
    }
}

impl<T: SoulsFile> Sidecar<T> {
    fn bytes(&self) -> Result<Vec<u8>> {
        Ok(sb_containers::write_file(&*self.data, self.compression)?)
    }
}

/// With the last backslash.
fn folder(name: &str) -> &str {
    name.rfind('\\').map_or("", |at| &name[..=at])
}

fn new_file(id: i32, name: String, bytes: Vec<u8>) -> BinderFile {
    BinderFile { flags: FileFlags::FLAG1, id, name: Some(name), bytes, compression_type: DcxType::Zlib }
}

/// 500 of `o000500`.
fn object_number(name: &str) -> Option<i32> {
    name.get(1..)?.parse().ok()
}
