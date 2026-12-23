use sb_contract::list::SelectMode;
use sb_contract::{AppError, Project, Result};
use sb_edit::Edit;
use sb_settings::Localization;

use super::views::ParamViews;
use crate::bank::ParamBanks;

/// Follows a link, which is what comes after `param/` (`ParamCommandQueue.cs`):
///
/// - `select/<view>/<param>[/<row ID>[/addOnly]]` and `view/..`, where the view is a number, `-1` for the active one, or
///   `new`. A row that isn't there leaves none selected;
/// - `back` and `search/<text>`, in the active view;
/// - `menu/ctrlVPopup` and `menu/massEdit[Single]CSV(Export|Import)/..`, which only open a window of the page;
/// - `menu/massEditRegex[/<script>]`, likewise: the page opens the command palette with the script. A link never runs it.
///
/// The other menus come with their packages.
pub fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
    match command {
        ["select" | "view", view, param, rest @ ..] => select(project, view, param, rest),
        ["back"] => {
            let view = project.parts.get::<ParamViews>()?.active();
            go_back(project, view)
        }
        ["search", text @ ..] if !text.is_empty() => {
            let view = project.parts.get::<ParamViews>()?.active();
            // A slash is a part of it
            ParamViews::update(project, view, |view| view.set_row_search(text.join("/")))
        }
        ["menu", "ctrlVPopup" | "massEditCSVImport"] => Ok(()),
        // The rows, the field with the rows, or the field
        ["menu", "massEditCSVExport", _]
        | ["menu", "massEditSingleCSVExport", _, _]
        | ["menu", "massEditSingleCSVImport", _] => Ok(()),
        ["menu", "massEditRegex", ..] => Ok(()),
        _ => Err(AppError::unsupported(format!("There is no \"param/{}\"", command.join("/")))),
    }
}

pub(super) fn go_back(project: &mut Project, view: u32) -> Result<()> {
    let past = project.parts.get::<ParamViews>()?.get(view)?.clone();
    let banks = project.parts.get::<ParamBanks>()?;
    let mut moved = past;
    moved.back(|row| banks.find(row).is_some());
    ParamViews::update(project, view, |view| *view = moved)
}

fn select(project: &mut Project, view: &str, param: &str, rest: &[&str]) -> Result<()> {
    let Some(doc) = project.parts.get::<ParamBanks>()?.primary.get(param).map(|doc| doc.id) else {
        let words = project.shared.get::<Localization>();
        return Err(AppError::not_found(words.format("PARAM_Edit_No_Param", &[&param])));
    };
    let view = match view {
        "new" => ParamViews::open(project)?,
        number => {
            let views = project.parts.get::<ParamViews>()?;
            number.parse().ok().filter(|number| views.get(*number).is_ok()).unwrap_or(views.active())
        }
    };
    let id = rest.first().map(|id| sb_params::parse_integer::<i32>(id).ok());
    let doc_of = project.parts.get::<ParamBanks>()?.doc(doc);
    let row = id.flatten().and_then(|id| {
        let doc = doc_of?;
        Some(doc.row_uid(doc.rows_with_id(id).next()?))
    });
    ParamViews::activate(project, view)?;
    ParamViews::update(project, view, |view| {
        view.select_param(doc);
        match (id, rest.get(1), row) {
            (None, ..) => {}
            (_, Some(&"addOnly"), Some(row)) => view.select(&[row], SelectMode::Add, None),
            (_, Some(&"addOnly"), None) => {}
            _ => view.select_row(row),
        }
    })
}

/// Selects the rows of an action in the view it came from. They can be of another param than the view shows by now.
pub(crate) fn reveal(project: &mut Project, view: u32, rows: &[u32]) {
    let Ok(banks) = project.parts.get::<ParamBanks>() else { return };
    let doc_of = |row: u32| Some(banks.find(row)?.0.id).filter(|doc| project.documents().is_open(*doc));
    let Some(doc) = rows.iter().find_map(|row| doc_of(*row)) else { return };
    let rows: Vec<_> = rows.iter().copied().filter(|row| doc_of(*row) == Some(doc)).collect();
    // The view can have been closed since
    let _ = ParamViews::update(project, view, |view| {
        view.select_param(doc);
        match view.active_row() {
            // As after a deletion: going back to nothing being selected is no use
            None => view.set_active(rows.first().copied()),
            Some(_) => view.select_row(rows.first().copied()),
        }
        view.select(&rows, SelectMode::Add, None);
    });
}
