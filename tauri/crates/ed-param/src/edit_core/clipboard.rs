use std::collections::HashSet;

use sb_contract::{AppError, DocId, Part, Project, Result};
use sb_params::DetachedRow;
use sb_settings::{Localization, ParamRowCopyBehavior, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::add::{IfTaken, InsertRows, NewNames, Place};
use super::views::ParamViews;
use crate::bank::{ParamBanks, ParamDoc};

/// The rows that were copied last, whichever view it was in (`ParamClipboard.cs`). There until the params are closed.
#[derive(Debug, Clone, Default)]
pub struct Clipboard {
    /// The param they are of. They can only be pasted there.
    pub param: Option<DocId>,
    pub rows: Vec<DetachedRow>,
}

impl Part for Clipboard {}

/// For the paste menu. The IDs after a paste are these plus the offset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardInfo {
    pub param: DocId,
    pub name: String,
    pub count: usize,
    pub min_id: i32,
    pub max_id: i32,
}

/// What Copy did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct Copied {
    pub count: usize,
    /// For the clipboard of the system, where the page puts it: a line for each row, as the setting for it says.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum PastePlace {
    /// By ID, after adding this whole number to it. A row whose ID is taken gets the next free one.
    Offset { offset: String },
    /// Behind the last selected row, with the next free IDs after its own.
    AfterSelection,
}

impl Clipboard {
    /// Copies rows of a param, in the order they have there.
    pub fn copy(project: &mut Project, doc: DocId, rows: &[u32]) -> Result<Copied> {
        let behavior = project.shared.get::<Settings>().param_editor.Param_RowCopyBehavior;
        let doc = project.parts.get::<ParamBanks>()?.doc(doc).ok_or_else(gone)?;
        let mut indices: Vec<_> = rows.iter().filter_map(|row| doc.index(*row)).collect();
        indices.sort_unstable();
        indices.dedup();
        let rows = indices.iter().map(|index| Ok(doc.param().copy_row(*index)?)).collect::<Result<Vec<_>>>()?;
        let line = |row: &DetachedRow| match behavior {
            ParamRowCopyBehavior::Name => row.name.clone(),
            ParamRowCopyBehavior::ID_Name => Some(format!("{};{}", row.id, row.name.as_deref().unwrap_or_default())),
            _ => Some(row.id.to_string()),
        };
        let text = rows.iter().filter_map(line).collect::<Vec<_>>().join("\n");
        let copied = Copied { count: rows.len(), text };
        let param = Some(doc.id);
        project.parts.insert(Self { param, rows });
        Ok(copied)
    }

    pub fn info(project: &Project) -> Option<ClipboardInfo> {
        let clipboard = project.parts.get::<Self>().ok()?;
        let doc = project.parts.get::<ParamBanks>().ok()?.doc(clipboard.param?)?;
        let ids = clipboard.rows.iter().map(|row| row.id);
        Some(ClipboardInfo {
            param: doc.id,
            name: doc.name.clone(),
            count: clipboard.rows.len(),
            min_id: ids.clone().min()?,
            max_id: ids.max()?,
        })
    }

    /// The paste into the param that a view shows (`ParamPasteMenu.cs`).
    pub fn paste(project: &Project, view: u32, place: &PastePlace) -> Result<InsertRows> {
        let shown = project.parts.get::<ParamViews>()?.get(view)?;
        Self::paste_into(project, shown.param(), shown.rows(), place)
    }

    /// The paste into a param that is shown, with these of its rows selected.
    pub fn paste_into(
        project: &Project,
        param: Option<DocId>,
        selected: &[u32],
        place: &PastePlace,
    ) -> Result<InsertRows> {
        let words = project.shared.get::<Localization>();
        let refused = |key: &str| AppError::refused(words.get(key));
        let empty = || refused("PARAM_PasteMenu_Clipboard_Empty");
        let clipboard = project.parts.get::<Self>().map_err(|_| empty())?;
        let banks = project.parts.get::<ParamBanks>()?;
        let doc = clipboard.param.and_then(|doc| banks.doc(doc)).filter(|_| !clipboard.rows.is_empty());
        let doc = doc.ok_or_else(empty)?;
        if param != Some(doc.id) {
            let name = param.and_then(|doc| banks.doc(doc)).map_or("-", |doc| &doc.name);
            return Err(AppError::refused(words.format("PARAM_PasteMenu_Different_Param", &[&doc.name, &name])));
        }
        let mut rows = clipboard.rows.clone();
        let place = match place {
            PastePlace::Offset { offset } => {
                let offset = sb_params::parse_integer::<i64>(offset);
                let offset = offset.map_err(|_| AppError::invalid(words.get("PARAM_PasteMenu_Invalid_Number")))?;
                for row in &mut rows {
                    let id = i64::from(row.id).checked_add(offset).and_then(|id| i32::try_from(id).ok());
                    row.id = id.ok_or_else(|| AppError::invalid(words.get("PARAM_PasteMenu_ID_Out_Of_Range")))?;
                }
                Place::ById(IfTaken::Next(1))
            }
            PastePlace::AfterSelection => {
                let last = selected.iter().filter_map(|row| doc.index(*row)).max();
                let last = last.ok_or_else(|| refused("PARAM_PasteMenu_No_Selection_Exists"))?;
                number_after(doc, last, &mut rows)
                    .ok_or_else(|| AppError::invalid(words.get("PARAM_PasteMenu_ID_Out_Of_Range")))?;
                Place::At(last + 1)
            }
        };
        Ok(InsertRows::new(doc.id, rows, place, NewNames::Suffix))
    }
}

/// Gives the rows the free IDs after that of the row at an index. `None` when there are no more.
fn number_after(doc: &ParamDoc, index: usize, rows: &mut [DetachedRow]) -> Option<()> {
    let used: HashSet<_> = doc.param().rows().iter().map(|row| row.id).collect();
    let mut next = doc.param().rows().get(index)?.id;
    for row in rows {
        next = next.checked_add(1)?;
        while used.contains(&next) {
            next = next.checked_add(1)?;
        }
        row.id = next;
    }
    Some(())
}

fn gone() -> AppError {
    AppError::not_found("The param isn't open any more")
}
