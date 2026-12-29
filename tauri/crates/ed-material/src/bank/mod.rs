//! The materials of the project and of the game: loading, saving, finding.
//!
//! [`MaterialBank`] is a part of the project. Each binder in it is a document, and each file in a binder has an id of the
//! project, which it keeps when it is renamed or moved, and gets back when its deletion is undone. Whoever changes a
//! material does so with an action of `edit`.

mod binder;
mod entries;
mod loading;
mod refresh;
mod saving;
mod vanilla;

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use sb_contract::{AppError, DocId, Part, ProjectType, Registry, Result};
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::Text;
use sb_resources::material_definitions::{shader_table, MaterialDefinition, MaterialPreview, ShaderTable};
use sb_settings::localization::Argument;
use sb_settings::Localization;

use crate::material::{name_key, short_name, Change, Material, MaterialSource};

pub use binder::{Binder, Content, MaterialFile};
pub(crate) use entries::Touched;
pub use loading::{load, unload, MaterialEditor};
pub use refresh::SavedMatbins;
pub use vanilla::VanillaMaterials;

/// The editor's id, also for the keys of its documents.
pub const EDITOR: &str = "material";

/// There are no commands: those are in `edit`, `analysis` and `scans`.
pub fn register(r: &mut Registry) {
    r.editor(Arc::new(MaterialEditor));
    r.service::<dyn sb_resources::material_definitions::Definitions>(Arc::new(MaterialEditor));
}

/// The materials of an open project.
#[derive(Debug)]
pub struct MaterialBank {
    game: ProjectType,
    /// The MTDs before the MATBINs, each in the order in which their names override each other.
    binders: Vec<Binder>,
    /// Files that were removed, with their binder: steps of other views can still change them before they come back.
    gone: HashMap<u32, (DocId, MaterialFile)>,
    lookup: OnceLock<Lookup>,
    /// Keep the last published source while the user edits a newer one.
    /// Only material names that the renderer has requested have an entry.
    preview: Mutex<HashMap<String, (u64, Arc<Material>)>>,
}

impl Part for MaterialBank {}

/// Made anew after files were added, removed or renamed.
#[derive(Debug, Default)]
struct Lookup {
    /// The binder of a file and its index there.
    places: HashMap<u32, (usize, usize)>,
    names: HashMap<(MaterialSource, Vec<u16>), Named>,
}

/// What has a short name.
#[derive(Debug, Default)]
struct Named {
    /// Those that can be read. Models get the last one.
    files: Vec<u32>,
    binders: Vec<usize>,
}

impl MaterialBank {
    fn new(game: ProjectType, binders: Vec<Binder>) -> Self {
        Self { game, binders, gone: HashMap::new(), lookup: OnceLock::new(), preview: Mutex::default() }
    }

    pub fn binders(&self) -> &[Binder] {
        &self.binders
    }

    pub fn binder(&self, doc: DocId) -> Option<&Binder> {
        self.binders.iter().find(|binder| binder.doc == doc)
    }

    fn lookup(&self) -> &Lookup {
        self.lookup.get_or_init(|| {
            let mut lookup = Lookup::default();
            for (at, binder) in self.binders.iter().enumerate() {
                for (index, file) in binder.files().iter().enumerate() {
                    lookup.places.insert(file.id, (at, index));
                    let key = (binder.source, name_key(short_name(&file.key)));
                    let named = lookup.names.entry(key).or_default();
                    if named.binders.last() != Some(&at) {
                        named.binders.push(at);
                    }
                    if file.material().is_some() {
                        named.files.push(file.id);
                    }
                }
            }
            lookup
        })
    }

    /// A file, with the binder it is in and its index there. `None` when it was deleted.
    pub fn find(&self, file: u32) -> Option<(&Binder, usize, &MaterialFile)> {
        let (binder, index) = *self.lookup().places.get(&file)?;
        let binder = &self.binders[binder];
        Some((binder, index, &binder.files()[index]))
    }

    /// The material in a file. An error when it isn't there any more or can't be read.
    pub fn material(&self, file: u32) -> Result<(&Binder, &MaterialFile, &Arc<Material>)> {
        let (binder, _, file) = self.find(file).ok_or_else(gone)?;
        Ok((binder, file, file.material().ok_or_else(gone)?))
    }

    fn named(&self, source: MaterialSource, name: &str) -> Option<&Named> {
        self.lookup().names.get(&(source, name_key(name)))
    }

    /// The file that models get for a short name, of one kind.
    pub fn file_named(&self, source: MaterialSource, name: &str) -> Option<u32> {
        self.named(source, name)?.files.last().copied()
    }

    /// The file that the path of a material in a model means. A MATBIN wins over an MTD.
    pub fn file_of(&self, path: &str) -> Option<u32> {
        let name = short_name(path);
        let file = |source| self.file_named(source, name);
        file(MaterialSource::Matbin).or_else(|| file(MaterialSource::Mtd))
    }

    /// The current edits, even before a preview refresh.
    pub fn definition(&self, name: &str) -> Option<MaterialDefinition> {
        Some(self.definition_of(name, self.current(name)?))
    }

    fn current(&self, name: &str) -> Option<&Arc<Material>> {
        let material = |source| {
            let files = self.named(source, name)?.files.iter().rev().filter_map(|file| self.material(*file).ok());
            // C# tells upper and lower case apart here, though not where it looks for the file of a material
            let mut files: Vec<_> =
                files.map(|(_, file, material)| (short_name(&file.key) == name, material)).collect();
            files.sort_by_key(|(is_exact, _)| !is_exact);
            files.first().map(|(_, material)| *material)
        };
        material(MaterialSource::Matbin).or_else(|| material(MaterialSource::Mtd))
    }

    fn definition_of(&self, name: &str, material: &Material) -> MaterialDefinition {
        match material {
            Material::Matbin(matbin) => MaterialDefinition::from_matbin(name, matbin, self.shaders()),
            Material::Mtd(mtd) => MaterialDefinition::from_mtd(name, mtd, self.shaders(), self.game),
        }
    }

    /// What is known about the shaders of the game. Loading the materials has read it.
    pub fn shaders(&self) -> &'static ShaderTable {
        shader_table(self.game)
    }

    /// Whether any file has this short name, also one that can't be read. Models can reach only one of them.
    pub fn is_name_taken(&self, source: MaterialSource, name: &str) -> bool {
        self.named(source, name).is_some()
    }

    /// How many binders have a file with this short name.
    pub fn binders_with_name(&self, source: MaterialSource, name: &str) -> usize {
        self.named(source, name).map_or(0, |named| named.binders.len())
    }

    /// The document of the binder that a file is in, or was in before it was removed.
    pub(crate) fn doc_of(&self, file: u32) -> Option<DocId> {
        self.find(file).map(|(binder, ..)| binder.doc).or_else(|| Some(self.gone.get(&file)?.0))
    }

    /// Changes a material and gives the change that takes it back, for the same entry when that has moved since. Only
    /// actions call this and the next ones; one that fails has changed nothing.
    pub(crate) fn change(&mut self, file: u32, change: &mut Change, touched: &mut Touched) -> Result<Change> {
        let place = self.lookup().places.get(&file).copied();
        let back = match (place, self.gone.get_mut(&file)) {
            (Some((binder, index)), _) => self.binders[binder].change(index, change, touched),
            (None, Some((_, file))) if touched.is_known() => file.change(change, touched),
            _ => return Err(gone()),
        };
        back.ok_or_else(|| AppError::not_found("What this changes isn't in the material any more"))
    }

    /// Gives a file another name and gives the old one.
    pub(crate) fn rename(&mut self, file: u32, key: Arc<str>) -> Result<Arc<str>> {
        let place = self.lookup().places.get(&file).copied();
        self.lookup = OnceLock::new();
        match (place, self.gone.get_mut(&file)) {
            (Some((binder, index)), _) => Ok(self.binders[binder].rename(index, key)),
            (None, Some((_, file))) => Ok(std::mem::replace(&mut file.key, key)),
            (None, None) => Err(gone()),
        }
    }

    /// Behind the end is the end: steps of other views can have removed files since the index was taken.
    pub(crate) fn insert(&mut self, doc: DocId, index: usize, file: MaterialFile) -> Result<()> {
        let binder = self.binders.iter_mut().find(|binder| binder.doc == doc).ok_or_else(gone)?;
        let file = self.gone.remove(&file.id).map_or(file, |(_, file)| file);
        binder.insert(index.min(binder.files().len()), file);
        self.lookup = OnceLock::new();
        Ok(())
    }

    pub(crate) fn remove(&mut self, file: u32) -> Result<(DocId, usize, MaterialFile)> {
        let (at, index) = *self.lookup().places.get(&file).ok_or_else(gone)?;
        self.lookup = OnceLock::new();
        let binder = &mut self.binders[at];
        let removed = binder.remove(index);
        self.gone.insert(file, (binder.doc, removed.clone()));
        Ok((binder.doc, index, removed))
    }
}

pub(crate) fn gone() -> AppError {
    AppError::not_found("The material isn't there any more")
}

/// The texts in the user's language, for what runs outside of a lock.
pub(crate) fn text_of(localization: Arc<Localization>) -> Text {
    Arc::new(move |key, arguments| {
        let arguments: Vec<_> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
        localization.format(key, &arguments)
    })
}

/// The order in which the names in binders override each other, the later ones winning: by path, so that those of an
/// expansion come after the base game's, and at the end the `devpatch` ones.
fn load_order(path: &str) -> (bool, Vec<u16>) {
    (to_lower_invariant(path).contains("devpatch"), name_key(path))
}

impl sb_resources::material_definitions::Definitions for MaterialEditor {
    fn find(&self, project: &sb_contract::Project, name: &str) -> Option<MaterialDefinition> {
        let bank = project.parts.get::<MaterialBank>().ok()?;
        let version = project.parts.get::<MaterialPreview>().map_or(0, |preview| preview.version(name));
        let mut preview = bank.preview.lock();
        let source = match preview.get(name) {
            Some((published, source)) if *published == version => source.clone(),
            _ => {
                preview.remove(name);
                let source = bank.current(name)?.clone();
                preview.insert(name.to_owned(), (version, source.clone()));
                source
            }
        };
        drop(preview);
        Some(bank.definition_of(name, &source))
    }

    fn available(&self, project: &sb_contract::Project) -> bool {
        project.parts.get::<MaterialBank>().is_ok_and(|bank| !bank.binders.is_empty())
    }
}
