//! An embedded collision belongs to the model binder. A GEOMBND instead has
//! independently editable high and low files, often shared with other models
//! in the same asset archive. Both are read lazily for the current model.
use crate::model_core::{
    self, Collision, ModelBank, ModelBinder, ModelContainer, ModelDoc, ModelViews, Reading, Source,
};
use parking_lot::Mutex;
use sb_containers::BinderFile;
use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_havok::HavokDocument;
use sb_project::{project_model::names::pure_file_name, vfs::VfsPath};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, TS)]
pub enum Layer {
    High,
    Low,
}

impl Layer {
    fn suffix(self) -> &'static str {
        match self {
            Self::High => "h",
            Self::Low => "l",
        }
    }
    pub fn other(self) -> Self {
        match self {
            Self::High => Self::Low,
            Self::Low => Self::High,
        }
    }
}

pub fn stale() -> AppError {
    AppError::conflict("The model or its collision changed. Refresh the collision tool.")
}

pub(super) fn find(entries: &[BinderFile], name: &str) -> Result<Option<usize>> {
    let mut matched = entries.iter().enumerate().filter_map(|(i, f)| {
        let full = f.name.as_deref()?;
        let lower = full.to_ascii_lowercase();
        (lower.contains(".hkx") && !lower.contains(".hkxpwv") && pure_file_name(full).eq_ignore_ascii_case(name))
            .then_some(i)
    });
    let first = matched.next();
    if matched.next().is_some() {
        return Err(AppError::conflict(format!("More than one collision file is named {name}")));
    }
    Ok(first)
}

#[derive(Debug, Clone)]
struct Revision {
    document: Arc<HavokDocument>,
    /// The first shape of a previously absent layer. Once published, undo
    /// never removes that entry from the binder.
    created: Option<Arc<HavokDocument>>,
}

#[derive(Debug)]
struct Stored {
    digest: [u8; 32],
    revision: Revision,
}

#[derive(Debug, Clone)]
pub struct Slot {
    pub layer: Layer,
    pub name: String,
    pub path: Option<VfsPath>,
    pub error: Option<String>,
    active: Option<Revision>,
    stored: Arc<Mutex<Option<Stored>>>,
}

impl Slot {
    fn empty(layer: Layer, name: String, path: Option<VfsPath>) -> Self {
        Self { layer, name, path, error: None, active: None, stored: Arc::default() }
    }

    fn read(&mut self, source: &Source, display: Option<&Collision>) -> Result<()> {
        if let Some(c) = display.filter(|c| self.matches(c)) {
            return self.set(c);
        }
        let Some(path) = &self.path else { return Ok(()) };
        let Some(binder) =
            ModelBinder::read(source.model.files.fs(), path, &Reading::new(source.game(), &source.settings)?)?
        else {
            return Ok(());
        };
        let Some(index) = find(binder.files(), &self.name)? else { return Ok(()) };
        let file = &binder.files()[index];
        let collision =
            model_core::read_collision(source, &self.name, Some(pure_file_name(path.file_name()).into()), &file.bytes);
        self.set(&collision)
    }

    pub fn matches(&self, c: &Collision) -> bool {
        self.name.eq_ignore_ascii_case(&c.name)
            && match (&self.path, &c.binder) {
                (Some(path), Some(name)) => pure_file_name(path.file_name()).eq_ignore_ascii_case(name),
                (None, None) => true,
                _ => false,
            }
    }

    fn set(&mut self, source: &Collision) -> Result<()> {
        let document =
            source.document.clone().ok_or_else(|| AppError::invalid(format!("Failed to decode {}", self.name)))?;
        let revision = Revision { document, created: None };
        self.active = Some(revision.clone());
        self.note(revision, source.digest);
        Ok(())
    }

    fn revision(&self) -> Option<Revision> {
        self.active.clone().or_else(|| {
            let original = self.stored.lock().as_ref()?.revision.created.clone()?;
            Some(Revision { document: original.clone(), created: Some(original) })
        })
    }

    fn note(&self, revision: Revision, digest: [u8; 32]) {
        *self.stored.lock() = Some(Stored { revision, digest });
    }

    pub fn document(&self) -> Option<Arc<HavokDocument>> {
        Some(self.revision()?.document)
    }

    pub fn original(&self) -> Option<Arc<HavokDocument>> {
        Some(self.stored.lock().as_ref()?.revision.document.clone())
    }

    pub fn dirty(&self) -> bool {
        self.document().is_some_and(|d| self.original().is_none_or(|o| !Arc::ptr_eq(&o, &d)))
    }

    pub fn replace(&mut self, document: HavokDocument) -> Result<()> {
        if let Some(error) = self.error.as_ref() {
            return Err(AppError::refused(error.clone()));
        }
        let document = Arc::new(document);
        let created = match self.revision() {
            Some(before) => before.created,
            None if self.path.is_some() => Some(document.clone()),
            None => return Err(AppError::refused("A model without an embedded collision cannot gain one")),
        };
        self.active = Some(Revision { document, created });
        Ok(())
    }

    pub(super) fn write(&self) -> Option<Write> {
        self.dirty().then(|| Some(Write { slot: self.clone(), revision: self.revision()? }))?
    }
}

#[derive(Debug, Clone)]
pub(super) struct Write {
    pub slot: Slot,
    revision: Revision,
}
impl Write {
    pub fn document(&self) -> &HavokDocument {
        &self.revision.document
    }
    pub fn digest(&self) -> Option<[u8; 32]> {
        Some(self.slot.stored.lock().as_ref()?.digest)
    }
    pub fn written(self, digest: [u8; 32]) {
        self.slot.note(self.revision, digest);
    }
}

#[derive(Clone, Debug)]
pub struct Files {
    pub slots: Vec<Slot>,
}

impl Files {
    fn read(
        cx: &TaskContext,
        source: &Source,
        container: &ModelContainer,
        name: &str,
        display: Option<&Collision>,
    ) -> Result<Self> {
        let mut slots = Vec::new();
        if container.has_end(".geombnd.dcx") {
            for layer in [Layer::High, Layer::Low] {
                let suffix = layer.suffix();
                let path = container.path.parent().join(&format!("{}_{suffix}.geomhkxbnd.dcx", container.name))?;
                slots.push(Slot::empty(layer, format!("{name}_{suffix}"), Some(path)));
            }
        } else {
            slots.push(Slot::empty(Layer::Low, display.map_or(name, |c| &c.name).to_owned(), None));
        }
        for slot in &mut slots {
            cx.check()?;
            if let Err(e) = slot.read(source, display) {
                slot.error = Some(e.to_string());
            }
        }
        Ok(Self { slots })
    }

    pub fn slot(&self, layer: Layer) -> Result<&Slot> {
        self.slots.iter().find(|s| s.layer == layer).ok_or_else(stale)
    }

    pub fn set(&mut self, layer: Layer, document: HavokDocument) -> Result<()> {
        self.slots.iter_mut().find(|s| s.layer == layer).ok_or_else(stale)?.replace(document)
    }
}

pub fn model(p: &Project, view: u32, id: DocId) -> Result<&ModelDoc> {
    let view = p.parts.get::<ModelViews>()?.get(view)?;
    if view.model() != Some(id) || view.loading().is_some() {
        return Err(stale());
    }
    p.parts.get::<ModelBank>()?.open(id)
}

pub fn load(cx: &TaskContext, view: u32, id: DocId) -> Result<Arc<Files>> {
    if let Some(files) = cx.read(|p| Ok(model(p, view, id)?.collision_files.clone()))? {
        return Ok(files);
    }
    let (source, container, name, display, version) = cx.read(|p| {
        let doc = model(p, view, id)?;
        let bank = p.parts.get::<ModelBank>()?;
        Ok((
            Source::of(p)?,
            bank.container(doc.container)?.clone(),
            doc.name.clone(),
            doc.collision().cloned(),
            p.documents().version(id).ok_or_else(stale)?,
        ))
    })?;
    let files = Arc::new(Files::read(cx, &source, &container, &name, display.as_ref())?);
    cx.edit(|p| {
        model(p, view, id)?;
        p.check_version(id, version)?;
        let doc = p.parts.get_mut::<ModelBank>()?.open_mut(id)?;
        Ok(doc.collision_files.get_or_insert(files).clone())
    })
}

/// One history step changes every affected shape in either or both layers.
/// Saves share the slot's stored state even with undo steps and staged reads.
pub struct Replace {
    pub id: DocId,
    pub before: Arc<Files>,
    pub after: Arc<Files>,
    pub description: Description,
}
impl Replace {
    pub fn execute(self, p: &mut Project, view: u32) -> Result<()> {
        model(p, view, self.id)?;
        p.execute(model_core::history(view), Box::new(self))?;
        Ok(())
    }
    fn set(&self, p: &mut Project, expect: &Arc<Files>, next: &Arc<Files>) -> Result<Changes> {
        let doc = p.parts.get_mut::<ModelBank>()?.open_mut(self.id)?;
        if !doc.collision_files.as_ref().is_some_and(|f| Arc::ptr_eq(f, expect)) {
            return Err(stale());
        }
        doc.set_collision_files(next.clone());
        Ok(Changes { docs: vec![self.id], ids: ChangedIds::All, ..Changes::default() })
    }
}

impl Action for Replace {
    fn apply(&mut self, p: &mut Project, _redo: bool) -> Result<Changes> {
        self.set(p, &self.before, &self.after)
    }
    fn undo(&mut self, p: &mut Project) -> Result<Changes> {
        self.set(p, &self.after, &self.before)
    }
    fn describe(&self) -> Description {
        self.description.clone()
    }
}
