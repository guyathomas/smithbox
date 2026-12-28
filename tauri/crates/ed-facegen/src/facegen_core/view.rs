//! What the editor shows: a face param, one of its faces and which of them are selected.

use std::collections::HashSet;

use ed_param::bank::ParamDoc;
use parking_lot::Mutex;
use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::list::SelectMode;
use sb_contract::{Event, Part, Project, Result};

use super::editor::EDITOR;
use super::params::FaceParams;

/// What the editor shows. A part of the project that needs only a shared lock.
#[derive(Debug, Default)]
pub struct FaceView(Mutex<State>);

#[derive(Debug, Default)]
struct State {
    /// The name of the param that was shown last.
    param: Option<String>,
    face: Option<ShownFace>,
    /// Which faces are selected besides, as long as that one is shown. Without any it is that one.
    selected: Vec<u32>,
    fields: FieldSearch,
    copied: Option<CopiedGroup>,
    outfit: ed_preview::wardrobe::Dressing,
}

impl Part for FaceView {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownFace {
    pub param: String,
    /// By its id in the project.
    pub row: u32,
    /// In the game.
    pub id: i32,
}

/// Which fields of the face are shown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldSearch {
    pub text: String,
    /// Whether a term has to be the whole text.
    pub exact: bool,
}

/// The values of a group of fields, copied from a face.
#[derive(Debug, Clone, PartialEq)]
pub struct CopiedGroup {
    pub title: String,
    pub param: String,
    pub values: Vec<(String, f64)>,
}

impl ShownFace {
    fn of(doc: &ParamDoc, index: usize) -> Self {
        Self { param: doc.name.clone(), row: doc.row_uid(index), id: doc.param().rows()[index].id }
    }
}

impl State {
    /// If the param no longer has the row, the first one with its ID takes its place, as the params were read again.
    fn update(&mut self, params: &FaceParams) {
        let Some(face) = &self.face else { return };
        let found = params.named(&face.param).and_then(|doc| {
            let index = doc.index(face.row).or_else(|| doc.rows_with_id(face.id).next())?;
            Some(ShownFace::of(doc, index))
        });
        if found.as_ref().map(|found| found.row) != Some(face.row) {
            self.selected.clear();
        }
        self.face = found;
    }

    fn selected(&self, doc: &ParamDoc) -> Vec<u32> {
        let mut rows: Vec<_> = self.selected.iter().filter_map(|row| doc.index(*row)).collect();
        rows.sort_unstable();
        let rows: Vec<_> = rows.into_iter().map(|index| doc.row_uid(index)).collect();
        match &self.face {
            Some(face) if rows.is_empty() => vec![face.row],
            _ => rows,
        }
    }
}

fn changed(project: &Project, change: ViewChange) {
    let editor = EDITOR.to_owned();
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view: 0, change }));
}

impl FaceView {
    pub fn outfit(&self) -> ed_preview::wardrobe::Dressing {
        self.0.lock().outfit.clone()
    }

    pub(crate) fn set_outfit(&self, project: &Project, outfit: ed_preview::wardrobe::Dressing) {
        self.0.lock().outfit = outfit;
        changed(project, ViewChange::Filter);
    }

    /// The face. When it was deleted nothing is shown any more.
    pub fn shown(&self, params: &FaceParams) -> Option<ShownFace> {
        let mut state = self.0.lock();
        state.update(params);
        state.face.clone()
    }

    /// The param whose faces are listed: the first one until another is chosen.
    pub fn param<'a>(&self, params: &FaceParams<'a>) -> Option<&'a ParamDoc> {
        let state = self.0.lock();
        state.param.as_ref().and_then(|name| params.named(name)).or_else(|| params.docs().next())
    }

    /// The selected faces in the order of the param. When others aren't, it is the one that is shown.
    pub fn selected(&self, params: &FaceParams) -> Vec<u32> {
        let mut state = self.0.lock();
        state.update(params);
        let doc = state.face.as_ref().and_then(|face| params.named(&face.param));
        doc.map_or_else(Vec::new, |doc| state.selected(doc))
    }

    /// Shows a face by its id in the project, or nothing. It is the only one that is selected then.
    pub fn show(&self, project: &Project, row: Option<u32>) -> Result<()> {
        self.show_with(project, row, Vec::new())
    }

    /// Shows a face and selects these, which are of the same param.
    pub fn show_with(&self, project: &Project, row: Option<u32>, selected: Vec<u32>) -> Result<()> {
        let params = FaceParams::of(project)?;
        let face = row.map(|row| params.find(row)).transpose()?.map(|(doc, index)| ShownFace::of(doc, index));
        let mut state = self.0.lock();
        let is_other = state.face != face;
        let selected = if selected.as_slice() == row.as_slice() { Vec::new() } else { selected };
        if !is_other && state.selected == selected {
            return Ok(());
        }
        if let Some(face) = &face {
            state.param = Some(face.param.clone());
        }
        state.face = face;
        state.selected = selected;
        drop(state);
        changed(project, if is_other { ViewChange::Active } else { ViewChange::Selection });
        Ok(())
    }

    /// Lists the faces of another param. None of them is shown yet.
    pub fn show_param(&self, project: &Project, doc: &ParamDoc) -> Result<()> {
        let params = FaceParams::of(project)?;
        if self.param(&params).is_some_and(|shown| shown.id == doc.id) {
            return Ok(());
        }
        let mut state = self.0.lock();
        state.param = Some(doc.name.clone());
        state.face = None;
        state.selected.clear();
        drop(state);
        changed(project, ViewChange::Active);
        Ok(())
    }

    /// Selects faces of the param that is listed. With several in the place of others the shown one stays when it is one of them:
    /// it is where a range began. Adding and toggling leave it as it is.
    pub fn select(&self, project: &Project, rows: &[u32], mode: SelectMode, active: Option<u32>) -> Result<()> {
        let params = FaceParams::of(project)?;
        let before = self.shown(&params).map(|face| face.row);
        let there = |row: &u32| before == Some(*row) || params.find(*row).is_ok();
        let rows: Vec<_> = rows.iter().copied().filter(there).collect();
        let Some(shown) = before.filter(|_| mode != SelectMode::Replace) else {
            let is_one = |row: &u32| rows.contains(row);
            let shown = before.filter(is_one).or(active.filter(is_one)).or(rows.first().copied());
            return self.show_with(project, shown, rows);
        };
        let mut selected = self.selected(&params);
        if mode == SelectMode::Add {
            let there: HashSet<_> = selected.iter().copied().collect();
            selected.extend(rows.into_iter().filter(|row| !there.contains(row)));
        } else {
            let (off, on): (Vec<_>, Vec<_>) = rows.into_iter().partition(|row| selected.contains(row));
            selected.retain(|row| !off.contains(row));
            selected.extend(on);
        }
        self.show_with(project, Some(shown), selected)
    }

    pub fn fields(&self) -> FieldSearch {
        self.0.lock().fields.clone()
    }

    pub fn search_fields(&self, project: &Project, search: FieldSearch) {
        let mut state = self.0.lock();
        if state.fields != search {
            state.fields = search;
            drop(state);
            changed(project, ViewChange::Filter);
        }
    }

    pub fn copied(&self) -> Option<CopiedGroup> {
        self.0.lock().copied.clone()
    }

    pub fn copy(&self, project: &Project, group: CopiedGroup) {
        self.0.lock().copied = Some(group);
        // For what can be pasted
        changed(project, ViewChange::Selection);
    }
}
