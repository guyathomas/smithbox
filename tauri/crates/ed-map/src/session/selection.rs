use sb_contract::list::SelectMode;
use sb_contract::{Project, Result};

use super::{MapSession, MapViews};

/// Selects objects in a view. Those that aren't in one of its maps are left out.
pub fn select(project: &mut Project, view: u32, objects: &[u32], mode: SelectMode) -> Result<()> {
    let session = project.parts.get::<MapSession>()?;
    let is_here = |id: &u32| session.map_of(*id).is_ok_and(|map| map.view() == view);
    let objects: Vec<_> = objects.iter().copied().filter(is_here).collect();
    let first = first_selected(project, view)?;
    let clears = mode == SelectMode::Replace && first.is_some();
    if !objects.is_empty() || clears {
        MapViews::update(project, view, |view| view.select(&objects, mode))?;
        show_map_of_selection(project, view, first)?;
    } else if mode == SelectMode::Replace {
        // Clearing even an empty view supersedes a link still waiting for its map.
        project.parts.get_mut::<MapViews>()?.cancel_jump();
    }
    Ok(())
}

pub(super) fn first_selected(project: &Project, view: u32) -> Result<Option<u32>> {
    Ok(project.parts.get::<MapViews>()?.get(view)?.objects().first().copied())
}

/// Picks the map of the first selected object, if that isn't the one it was before
/// (`MapEditorView.SyncActiveMapToSelection`). So a map that the user picks stays, whatever is selected.
pub(super) fn show_map_of_selection(project: &mut Project, view: u32, before: Option<u32>) -> Result<()> {
    let Some(first) = first_selected(project, view)?.filter(|first| Some(*first) != before) else { return Ok(()) };
    let map = project.parts.get::<MapSession>()?.map_of(first)?.name().to_owned();
    MapViews::update(project, view, |view| view.show_map(Some(&map)))
}
