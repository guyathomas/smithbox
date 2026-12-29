//! EDGE and GRASS have identical history semantics. A replacement keeps
//! the object ID and shares the saved revision with in-flight writes.
//! Undo can remove a newly created sidecar until it is first published.
use super::{history, ModelBank, ModelDoc, ModelObject, ModelViews, Sidecar};
use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result};
use sb_edit::Edit;
use sb_mapfiles::{edge::Edge, grass::Grass};
use std::sync::Arc;

pub(crate) trait Contents: Send + Sync + Clone + 'static {
    fn entry(doc: &mut ModelDoc) -> Option<&mut Sidecar<Self>>;
    fn object(value: Sidecar<Self>) -> ModelObject;
}
impl Contents for Edge {
    fn entry(doc: &mut ModelDoc) -> Option<&mut Sidecar<Self>> {
        doc.edge.as_mut()
    }
    fn object(value: Sidecar<Self>) -> ModelObject {
        ModelObject::Edge(value)
    }
}
impl Contents for Grass {
    fn entry(doc: &mut ModelDoc) -> Option<&mut Sidecar<Self>> {
        doc.grass.as_mut()
    }
    fn object(value: Sidecar<Self>) -> ModelObject {
        ModelObject::Grass(value)
    }
}

struct Replace<T> {
    doc: DocId,
    before: Option<Sidecar<T>>,
    after: Sidecar<T>,
    description: Description,
}

fn stale() -> AppError {
    AppError::conflict("The model or its attached file changed. Try again.")
}

pub(crate) fn edit_sidecar<T: Contents>(
    p: &mut Project,
    view: u32,
    doc: DocId,
    contents: T,
    label: String,
) -> Result<()> {
    let active = p.parts.get::<ModelViews>()?.get(view)?;
    if active.model() != Some(doc) || active.loading().is_some() {
        return Err(stale());
    }
    let before = T::entry(p.parts.get_mut::<ModelBank>()?.open_mut(doc)?).map(|s| s.clone());
    let after = if let Some(existing) = &before {
        let mut next = existing.clone();
        next.data = Arc::new(contents);
        next
    } else {
        let mut sidecar = Sidecar::created(contents);
        sidecar.object = ModelBank::new_objects(p, doc, 1)?.start;
        sidecar
    };
    let action = Replace { doc, before, after, description: Description::new(label) };
    p.execute(history(view), Box::new(action))?;
    Ok(())
}

impl<T: Contents> Replace<T> {
    fn set(&self, p: &mut Project, new: Option<&Sidecar<T>>) -> Result<Changes> {
        let doc = p.parts.get_mut::<ModelBank>()?.open_mut(self.doc)?;
        let id = self.after.object;
        match (T::entry(doc), new) {
            (Some(current), _) if current.object != id => return Err(stale()),
            (Some(current), Some(next)) => current.data = next.data.clone(),
            (None, Some(next)) if self.before.is_none() => doc.insert(0, id, T::object(next.clone()))?,
            (Some(current), None) => {
                if current.is_new() {
                    doc.remove(id)?;
                    ModelViews::deselect(p, &[id])
                }
            }
            _ => return Err(stale()),
        }
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::All, ..Changes::default() })
    }
}

impl<T: Contents> Action for Replace<T> {
    fn apply(&mut self, p: &mut Project, _redo: bool) -> Result<Changes> {
        self.set(p, Some(&self.after))
    }
    fn undo(&mut self, p: &mut Project) -> Result<Changes> {
        self.set(p, self.before.as_ref())
    }
    fn describe(&self) -> Description {
        self.description.clone()
    }
}
