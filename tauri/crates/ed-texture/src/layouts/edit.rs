//! Which cells the views have selected, and the edits of layouts (`LayoutEditor.cs`, `LayoutActions.cs`). Every edit is an
//! [`EditLayout`] in the history of its view.

use std::collections::{BTreeSet, HashMap, HashSet};

use sb_contract::event::ViewChange;
use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Part, Project, Result};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::bank::{sheet_in, LayoutBank, LayoutContainer, Sheet};
use super::document::{Attribute, Element, Lead};
use super::geometry::{next_name, next_slot, split_number, CellPlace};
use super::layout::{
    cell_like, cells_of, is_half, new_layout, place_of, places_of, rect_of, sync_original, Layout, LayoutSource,
};
use crate::edit::{emit, TextureViews};
use crate::transfer::CellRect;

/// The selected cells of each view, for the sheet they were selected on.
#[derive(Debug, Default)]
pub struct CellSelection(HashMap<u32, (u32, HashSet<u32>)>);

impl Part for CellSelection {}

/// Selects cells of the sheet that a view shows. Those of others are left out.
pub fn select(project: &mut Project, view: u32, cells: &[u32]) -> Result<()> {
    let Some(sheet) = sheet_in(project, view)? else { return Ok(()) };
    let bank = project.parts.get::<LayoutBank>()?;
    let known: HashSet<_> = match bank.atlas_of(&sheet.entry, &sheet.name) {
        Some(found) => cells_of(found.atlas).map(|cell| cell.id).collect(),
        None => HashSet::new(),
    };
    let cells: HashSet<_> = cells.iter().copied().filter(|cell| known.contains(cell)).collect();
    let selection = project.parts.get_mut::<CellSelection>()?;
    let old = selection.0.insert(view, (sheet.texture, cells.clone()));
    if old.is_none_or(|(texture, old)| texture != sheet.texture || old != cells) {
        emit(project, view, ViewChange::Selection);
    }
    Ok(())
}

/// The selected cells of an atlas that a view shows, in its order. The first is the one whose fields are shown.
pub fn selected<'a>(project: &Project, view: u32, sheet: &Sheet, atlas: &'a Element) -> Vec<&'a Element> {
    let selection = project.parts.get::<CellSelection>().ok().and_then(|selection| selection.0.get(&view));
    let Some((_, cells)) = selection.filter(|(texture, _)| *texture == sheet.texture) else { return Vec::new() };
    cells_of(atlas).filter(|cell| cells.contains(&cell.id)).collect()
}

/// What a step does to a layout.
#[derive(Debug, Clone)]
pub enum LayoutChange {
    /// A cell or an atlas gets other attributes.
    Attributes(u32, Vec<Attribute>),
    /// Into an atlas, where it comes to be the cell at this index.
    Insert {
        atlas: u32,
        index: usize,
        cell: Element,
        lead: Lead,
    },
    Remove(u32),
    /// A layout into a container.
    InsertLayout(DocId, Box<Layout>),
    RemoveLayout(DocId, String),
}

impl LayoutChange {
    /// Makes the change and becomes the one that takes it back. After an error neither has happened. Gives the document, unless
    /// a cell was changed that is removed for now, and the cell that came.
    fn flip(&mut self, bank: &mut LayoutBank) -> Result<(Option<DocId>, Option<u32>)> {
        Ok(match self {
            Self::Attributes(id, attributes) => (bank.swap_attributes(*id, attributes)?, None),
            Self::Insert { atlas, index, cell, lead } => {
                let id = cell.id;
                let doc = bank.insert(*atlas, *index, cell.clone(), lead.clone())?;
                *self = Self::Remove(id);
                (Some(doc), Some(id))
            }
            Self::Remove(id) => {
                let (doc, atlas, index, cell, lead) = bank.remove(*id)?;
                *self = Self::Insert { atlas, index, cell, lead };
                (Some(doc), None)
            }
            Self::InsertLayout(doc, layout) => {
                let (doc, key) = (*doc, layout.key.clone());
                bank.add_layout(doc, (**layout).clone())?;
                *self = Self::RemoveLayout(doc, key);
                (Some(doc), None)
            }
            Self::RemoveLayout(doc, key) => {
                let doc = *doc;
                *self = Self::InsertLayout(doc, Box::new(bank.remove_layout(doc, key)?));
                (Some(doc), None)
            }
        })
    }

    fn id(&self) -> Option<u32> {
        match self {
            Self::Attributes(id, _) | Self::Remove(id) => Some(*id),
            Self::Insert { cell, .. } => Some(cell.id),
            Self::InsertLayout(..) | Self::RemoveLayout(..) => None,
        }
    }
}

/// One step in a layout. Each of its changes takes the place of what it replaces, so that the action always holds the way back.
pub struct EditLayout {
    changes: Vec<LayoutChange>,
    description: Description,
    /// Selects the cells that come.
    view: u32,
}

impl EditLayout {
    /// The changes are made in this order. An index counts what those before it did.
    pub fn new(view: u32, name: impl Into<String>, changes: Vec<LayoutChange>) -> Self {
        Self { changes, description: Description::new(name), view }
    }

    fn run(&mut self, project: &mut Project, backwards: bool) -> Result<Changes> {
        let bank = project.parts.get_mut::<LayoutBank>()?;
        let last = self.changes.len();
        let index = |step: usize| if backwards { last - 1 - step } else { step };
        let (mut docs, mut came) = (BTreeSet::new(), Vec::new());
        for step in 0..last {
            match self.changes[index(step)].flip(bank) {
                Ok((doc, cell)) => {
                    docs.extend(doc);
                    came.extend(cell);
                }
                Err(error) => {
                    for step in (0..step).rev() {
                        if let Err(error) = self.changes[index(step)].flip(bank) {
                            tracing::error!("A change of a layout couldn't be taken back: {error}");
                        }
                    }
                    return Err(error);
                }
            }
        }
        if let Err(error) = select_new(project, self.view, &came) {
            tracing::warn!("The new cells weren't selected: {error}");
        }
        let ids: BTreeSet<_> = self.changes.iter().filter_map(LayoutChange::id).collect();
        let ids = ChangedIds::These(ids.into_iter().collect());
        Ok(Changes { docs: docs.into_iter().collect(), ids, reveal: None })
    }
}

/// Unless the view shows another sheet than theirs.
fn select_new(project: &mut Project, view: u32, cells: &[u32]) -> Result<()> {
    // The view can be closed
    let is_open = project.parts.get::<TextureViews>()?.get(view).is_ok();
    let Some(sheet) = is_open.then(|| sheet_in(project, view)).transpose()?.flatten() else { return Ok(()) };
    let atlas = project.parts.get::<LayoutBank>()?.atlas_of(&sheet.entry, &sheet.name);
    let is_shown = atlas.is_some_and(|found| cells_of(found.atlas).any(|cell| cells.contains(&cell.id)));
    if is_shown {
        select(project, view, cells)?;
    }
    Ok(())
}

impl Action for EditLayout {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        self.run(project, false)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.run(project, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// The sheet of a view with its layout, which can be edited.
pub(super) struct Edited<'a> {
    pub sheet: Sheet,
    pub atlas: &'a Element,
    pub selected: Vec<&'a Element>,
}

impl<'a> Edited<'a> {
    pub fn of(project: &'a Project, view: u32) -> Result<Self> {
        let edited = Self::shown(project, view)?;
        let found = project.parts.get::<LayoutBank>()?.atlas(edited.atlas.id)?;
        check_editable(project, found.layout)?;
        Ok(edited)
    }

    /// Also one that can only be read.
    pub fn shown(project: &'a Project, view: u32) -> Result<Self> {
        let words = project.shared.get::<Localization>();
        let sheet = sheet_in(project, view)?;
        let sheet = sheet.ok_or_else(|| AppError::refused(words.get("TEXVIEW_Layout_No_Texture")))?;
        let found = project.parts.get::<LayoutBank>()?.atlas_of(&sheet.entry, &sheet.name);
        let found = found.ok_or_else(|| AppError::refused(words.format("TEXVIEW_Layout_None", &[&sheet.name])))?;
        let selected = selected(project, view, &sheet, found.atlas);
        Ok(Self { sheet, atlas: found.atlas, selected })
    }

    /// What a new cell looks like: the first selected one, or else the last.
    pub fn template(&self) -> Option<&'a Element> {
        self.selected.first().copied().or_else(|| cells_of(self.atlas).last())
    }

    fn cell(&self, id: u32) -> Result<&'a Element> {
        cells_of(self.atlas).find(|cell| cell.id == id).ok_or_else(super::bank::gone)
    }
}

pub(super) fn check_editable(project: &Project, layout: &Layout) -> Result<()> {
    match &layout.problem {
        Some(problem) => {
            let words = project.shared.get::<Localization>();
            Err(AppError::refused(words.format("TEXVIEW_Layout_Read_Only_Parse", &[&problem.as_str()])))
        }
        None => Ok(()),
    }
}

fn step_name(project: &Project, key: &str, name: &str) -> String {
    format!("{}: {name}", project.shared.get::<Localization>().get(key))
}

/// `a.png, b.png`, or how many when there are more.
fn names(cells: &[&Element]) -> String {
    let names = cells.iter().take(3).filter_map(|cell| cell.get("name")).collect::<Vec<_>>().join(", ");
    match cells.len() {
        0..=3 => names,
        count => format!("{names}, ... ({count})"),
    }
}

/// One of the numbers of a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum CellNumber {
    X,
    Y,
    Width,
    Height,
    OriginalWidth,
    OriginalHeight,
}

impl CellNumber {
    /// The attribute, and the key of its label.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::X => ("x", "TEXVIEW_Layout_Field_X"),
            Self::Y => ("y", "TEXVIEW_Layout_Field_Y"),
            Self::Width => ("width", "TEXVIEW_Layout_Field_Width"),
            Self::Height => ("height", "TEXVIEW_Layout_Field_Height"),
            Self::OriginalWidth => ("originalWidth", "TEXVIEW_Layout_Field_Original_Width"),
            Self::OriginalHeight => ("originalHeight", "TEXVIEW_Layout_Field_Original_Height"),
        }
    }
}

/// What to do with cells.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum CellChange {
    /// By pixels of the sheet.
    Move {
        x: i32,
        y: i32,
    },
    /// All of them get this place and size.
    Place {
        rect: CellRect,
    },
    Name {
        name: String,
    },
    Number {
        field: CellNumber,
        value: i32,
    },
    /// Only those that say whether they are.
    Half {
        half: bool,
    },
}

impl CellChange {
    fn key(&self) -> &'static str {
        match self {
            Self::Move { .. } => "TEXVIEW_Layout_Step_Move",
            Self::Place { .. } => "TEXVIEW_Layout_Step_Resize",
            Self::Name { .. } => "TEXVIEW_Layout_Field_Name",
            Self::Number { field, .. } => field.names().1,
            Self::Half { .. } => "TEXVIEW_Layout_Field_Half",
        }
    }

    fn apply(&self, cell: &mut Element) {
        let set = |cell: &mut Element, values: [(&str, i32); 2]| {
            values.iter().for_each(|(name, value)| cell.set(name, value.to_string()));
        };
        match self {
            Self::Move { x, y } => {
                let rect = rect_of(cell);
                set(cell, [("x", rect.x.saturating_add(*x)), ("y", rect.y.saturating_add(*y))]);
            }
            Self::Place { rect } => {
                set(cell, [("x", rect.x), ("y", rect.y)]);
                set(cell, [("width", rect.width.max(1)), ("height", rect.height.max(1))]);
                sync_original(cell);
            }
            Self::Name { name } => cell.set("name", name.trim()),
            Self::Number { field, value } => {
                let name = field.names().0;
                match field {
                    CellNumber::Width | CellNumber::Height => {
                        cell.set(name, value.max(&1).to_string());
                        sync_original(cell);
                    }
                    CellNumber::X | CellNumber::Y => cell.set(name, value.to_string()),
                    _ if cell.has(name) => cell.set(name, value.to_string()),
                    _ => {}
                }
            }
            Self::Half { half } if cell.has("half") && is_half(cell) != *half => {
                cell.set("half", if *half { "1" } else { "0" });
            }
            Self::Half { .. } => {}
        }
    }
}

/// `None` when nothing would be different.
pub fn change_cells(project: &Project, view: u32, cells: &[u32], change: &CellChange) -> Result<Option<EditLayout>> {
    if matches!(change, CellChange::Name { name } if name.trim().is_empty()) {
        return Ok(None);
    }
    let edited = Edited::of(project, view)?;
    let (mut changes, mut changed) = (Vec::new(), Vec::new());
    for id in cells.iter().collect::<BTreeSet<_>>() {
        let old = edited.cell(*id)?;
        let mut cell = old.clone();
        change.apply(&mut cell);
        if cell.attributes != old.attributes {
            changes.push(LayoutChange::Attributes(*id, cell.attributes));
            changed.push(old);
        }
    }
    let step = step_name(project, change.key(), &names(&changed));
    Ok((!changes.is_empty()).then(|| EditLayout::new(view, step, changes)))
}

/// Removes the selected cells. `None` when there are none.
pub fn delete_selected(project: &Project, view: u32) -> Result<Option<EditLayout>> {
    let edited = Edited::of(project, view)?;
    let step = step_name(project, "TEXVIEW_Layout_Delete", &names(&edited.selected));
    // The last first, so that each comes back to its index
    let changes: Vec<_> = edited.selected.iter().rev().map(|cell| LayoutChange::Remove(cell.id)).collect();
    Ok((!changes.is_empty()).then(|| EditLayout::new(view, step, changes)))
}

/// A new cell for an atlas, with an id.
pub(super) fn insert(
    project: &Project,
    atlas: &Element,
    index: usize,
    template: Option<&Element>,
    place: &CellPlace,
) -> LayoutChange {
    let mut cell = cell_like(template, &place.name, place.rect);
    cell.id = project.new_id();
    LayoutChange::Insert { atlas: atlas.id, index, cell, lead: Lead::Same }
}

/// Adds a cell after the one it looks like.
fn add(project: &Project, view: u32, edited: &Edited, key: &str, rect: CellRect) -> EditLayout {
    let template = edited.template();
    let place = CellPlace {
        name: next_name(&places_of(edited.atlas), template.and_then(|cell| cell.get("name")).as_deref()),
        rect,
    };
    let after = template.and_then(|like| cells_of(edited.atlas).position(|cell| cell.id == like.id));
    let change = insert(project, edited.atlas, after.map_or(0, |index| index + 1), template, &place);
    EditLayout::new(view, step_name(project, key, &place.name), vec![change])
}

/// Adds a cell like the selected or last one in the next free place of its grid, with the next number. `None` when no place is
/// free.
pub fn add_next(project: &Project, view: u32) -> Result<Option<EditLayout>> {
    let edited = Edited::of(project, view)?;
    let like = edited.template().map(rect_of);
    let slot = next_slot(&places_of(edited.atlas), like, edited.sheet.width, edited.sheet.height);
    Ok(slot.map(|rect| add(project, view, &edited, "TEXVIEW_Layout_Add_Next", rect)))
}

/// Adds a cell that the user drew. `None` when it has no size.
pub fn draw(project: &Project, view: u32, rect: CellRect) -> Result<Option<EditLayout>> {
    if rect.width < 1 || rect.height < 1 {
        return Ok(None);
    }
    let edited = Edited::of(project, view)?;
    Ok(Some(add(project, view, &edited, "TEXVIEW_Layout_Step_Draw", rect)))
}

/// Columns and rows of new cells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CellGrid {
    pub x: i32,
    pub y: i32,
    pub columns: u32,
    pub rows: u32,
    pub width: i32,
    pub height: i32,
    pub spacing: i32,
    /// The names are this, a number, and the suffix. Numbers that are taken are left out.
    pub prefix: String,
    pub digits: u32,
    pub suffix: String,
    pub start: u32,
    /// Leaves out places that other cells are on.
    pub skip_occupied: bool,
}

const MOST_COLUMNS: u32 = 256;

/// Adds a grid of cells in one step. `None` when all its places are taken.
pub fn generate(project: &Project, view: u32, grid: &CellGrid) -> Result<Option<EditLayout>> {
    let edited = Edited::of(project, view)?;
    let template = edited.template();
    let cells = places_of(edited.atlas);
    let mut taken: HashSet<_> = cells.iter().map(|cell| cell.name.to_lowercase()).collect();
    let (width, height) = (grid.width.max(1), grid.height.max(1));
    let digits = grid.digits.clamp(1, 12) as usize;
    let mut number = u64::from(grid.start);
    let mut changes = Vec::new();
    let place = |start: i32, size: i32, index: u32| {
        let place = i64::from(start) + i64::from(index) * (i64::from(size) + i64::from(grid.spacing));
        i32::try_from(place).map_err(|_| AppError::invalid("The grid is too large"))
    };
    for row in 0..grid.rows.clamp(1, MOST_COLUMNS) {
        for column in 0..grid.columns.clamp(1, MOST_COLUMNS) {
            let rect = CellRect { x: place(grid.x, width, column)?, y: place(grid.y, height, row)?, width, height };
            if grid.skip_occupied && cells.iter().any(|cell| cell.rect.overlaps(&rect)) {
                continue;
            }
            let name = loop {
                let name = format!("{}{number:0digits$}{}", grid.prefix, grid.suffix);
                number += 1;
                if taken.insert(name.to_lowercase()) {
                    break name;
                }
            };
            let index = cells.len() + changes.len();
            changes.push(insert(project, edited.atlas, index, template, &CellPlace { name, rect }));
        }
    }
    let count = changes.len().to_string();
    let step = step_name(project, "TEXVIEW_Layout_Grid_Header", &count);
    Ok((!changes.is_empty()).then(|| EditLayout::new(view, step, changes)))
}

/// The place, size and name of the selected or last cell for a grid, with the next free number. The rest is as it was.
pub fn grid_from_selected(project: &Project, view: u32, grid: CellGrid) -> Result<CellGrid> {
    let edited = Edited::of(project, view)?;
    let Some(place) = edited.template().map(place_of) else { return Ok(grid) };
    let CellRect { x, y, width, height } = place.rect;
    let grid = CellGrid { x, y, width, height, ..grid };
    let Some((prefix, number, suffix)) = split_number(&place.name) else { return Ok(grid) };
    let next = next_name(&places_of(edited.atlas), Some(&place.name));
    Ok(CellGrid {
        prefix: prefix.to_owned(),
        digits: number.len() as u32,
        suffix: suffix.to_owned(),
        start: split_number(&next).and_then(|(_, number, _)| number.parse().ok()).unwrap_or(grid.start),
        ..grid
    })
}

/// The container that a layout for the sheet can be added to: the binder beside its TPF.
pub(super) fn container_for<'a>(project: &'a Project, sheet: &Sheet) -> Result<Option<&'a LayoutContainer>> {
    let bank = project.parts.get::<LayoutBank>()?;
    if bank.atlas_of(&sheet.entry, &sheet.name).is_some() {
        return Ok(None);
    }
    Ok(bank.beside(&sheet.entry).filter(|container| container.template().is_some()))
}

/// Adds a layout without cells for the sheet of a view, which looks like the others of the binder.
pub fn create_layout(project: &Project, view: u32) -> Result<EditLayout> {
    let words = project.shared.get::<Localization>();
    let sheet = sheet_in(project, view)?;
    let sheet = sheet.ok_or_else(|| AppError::refused(words.get("TEXVIEW_Layout_No_Texture")))?;
    let container = container_for(project, &sheet)?;
    let container = container.ok_or_else(|| AppError::refused(words.get("TEXVIEW_Layout_None_No_Binder")))?;
    let like = container.template().ok_or_else(super::bank::gone)?;
    let mut document = new_layout(like, &sheet.name, sheet.width, sheet.height).ok_or_else(super::bank::gone)?;
    document.number(&mut project.ids(document.count() as u32));
    let folder = &like.key[..like.key.rfind(['\\', '/']).map_or(0, |slash| slash + 1)];
    let key = format!("{folder}{}.layout", sheet.name);
    let layout =
        Layout { key, source: LayoutSource::Binder, original: document.to_bytes().into(), document, problem: None };
    let step = step_name(project, "TEXVIEW_Layout_Create", &sheet.name);
    Ok(EditLayout::new(view, step, vec![LayoutChange::InsertLayout(container.doc, Box::new(layout))]))
}
