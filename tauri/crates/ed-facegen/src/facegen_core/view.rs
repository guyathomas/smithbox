//! The face that the editor shows.

use parking_lot::Mutex;
use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{Event, Part, Project, Result};

use super::editor::EDITOR;
use super::params::FaceParams;

/// The face that the editor shows. A part of the project that needs only a shared lock.
#[derive(Debug, Default)]
pub struct FaceView(Mutex<Option<ShownFace>>);

impl Part for FaceView {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownFace {
    pub param: String,
    /// By its id in the project.
    pub row: u32,
    /// In the game.
    pub id: i32,
}

impl FaceView {
    /// If the param no longer has the row, the first one with its ID takes its place, as the params were read again. Without one
    /// nothing is shown any more.
    pub fn shown(&self, params: &FaceParams) -> Option<ShownFace> {
        let mut shown = self.0.lock();
        let found = shown.as_ref().and_then(|face| {
            let doc = params.named(&face.param)?;
            let index = doc.index(face.row).or_else(|| doc.rows_with_id(face.id).next())?;
            Some(ShownFace { param: doc.name.clone(), row: doc.row_uid(index), id: doc.param().rows()[index].id })
        });
        shown.clone_from(&found);
        found
    }

    /// Shows a face by its id in the project, or nothing.
    pub fn show(&self, project: &Project, row: Option<u32>) -> Result<()> {
        let params = FaceParams::of(project)?;
        let face = match row {
            Some(row) => {
                let (doc, index) = params.find(row)?;
                Some(ShownFace { param: doc.name.clone(), row, id: doc.param().rows()[index].id })
            }
            None => None,
        };
        let mut shown = self.0.lock();
        if *shown != face {
            *shown = face;
            drop(shown);
            let editor = EDITOR.to_owned();
            let change = ViewChange::Active;
            project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view: 0, change }));
        }
        Ok(())
    }
}
