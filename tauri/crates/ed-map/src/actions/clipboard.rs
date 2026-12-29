//! Copy and paste, as the user does it.

use sb_contract::{Changes, DocId, Project, Registry, Result};
use sb_edit::Edit;
use sb_io::Vector3;
use sb_maps::query_core::Random;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::add::Added;
use super::commands::{run, OfObjects};
use super::paste::{copy_objects, paste, paste_back, CopiedObjects, PasteOptions};
use crate::session::{MapSession, MapViews};

pub(super) fn register(r: &mut Registry) {
    r.edit("map/object/copy", |project, args: OfObjects| {
        let copied = copy_objects(project, &args.objects)?;
        // Without a selection, what was copied before stays
        if !copied.is_empty() {
            project.parts.insert(copied);
        }
        Ok(describe(project))
    });
    r.query("map/object/copied", |project, (): ()| Ok(describe(project)));
    r.edit("map/object/paste", |project, args: Paste| {
        run(project, |project| {
            let view = project.parts.get::<MapSession>()?.map(args.map)?.view();
            let options = options(project, args.at, view)?;
            let step = paste(project, copied(project), args.map, &options, &mut Random::new())?;
            Ok(step.map(|Added { step, .. }| step))
        })
    });
    r.edit("map/object/paste-back", |project, args: PasteBack| {
        project.take_back()?;
        let options = options(project, args.at, project.parts.get::<MapViews>()?.active())?;
        let pasted = paste_back(project, copied(project), &options, &mut Random::new())?;
        let words = project.shared.get::<Localization>();
        let skipped = || words.format("MAP_Clipboard_Source_Not_Loaded", &[&pasted.skipped]);
        let warning = (pasted.skipped > 0).then(skipped);
        let changes = pasted.steps.into_iter().map(|added| added.step.run(project)).collect::<Result<_>>()?;
        Ok(PastedMaps { changes, warning })
    });
}

fn copied(project: &Project) -> &CopiedObjects {
    static NOTHING: CopiedObjects = CopiedObjects::NOTHING;
    project.parts.get().unwrap_or(&NOTHING)
}

fn options(project: &Project, at: Option<[f32; 3]>, view: u32) -> Result<PasteOptions> {
    let cfg = project.shared.get::<Settings>();
    let point = match at {
        Some([x, y, z]) => Some(Vector3::new(x, y, z)),
        None if cfg.map_editor.MapEditor_Paste_At_Placement_Orb && crate::scene::stage(project, view).is_ok() => {
            Some(crate::scene::placement(project, view)?)
        }
        None => None,
    };
    Ok(PasteOptions::from_settings(&cfg, point))
}

/// What is copied, for all views of the Map Editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct Clipboard {
    pub count: usize,
    /// The name of one object, or else how many there are.
    pub text: String,
    /// The names of the maps that they are from.
    pub maps: Vec<String>,
    /// Which of these maps are open.
    pub open: Vec<DocId>,
}

fn describe(project: &Project) -> Clipboard {
    let copied = copied(project);
    let maps: Vec<_> = copied.maps().into_iter().map(str::to_owned).collect();
    let session = project.parts.get::<MapSession>().ok();
    let open = maps.iter().filter_map(|name| Some(session?.find(name)?.id())).collect();
    Clipboard { count: copied.len(), text: copied.describe(project), maps, open }
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct Paste {
    pub map: DocId,
    /// Where the user places things in the viewport, if there is one. The settings say whether it counts.
    pub at: Option<[f32; 3]>,
}

/// Pastes each object into the map it is from.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct PasteBack {
    /// As for `map/object/paste`, for each map.
    pub at: Option<[f32; 3]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct PastedMaps {
    /// Of one step for each view that has some of the maps.
    pub changes: Vec<Changes>,
    /// That some objects weren't pasted, because their map isn't open.
    pub warning: Option<String>,
}
