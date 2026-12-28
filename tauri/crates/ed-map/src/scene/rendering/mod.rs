//! Per-viewport rendering controls. A model preview uses one GI volume around the
//! origin. Map views instead report the volumes, files and lights of their open maps.
mod effects;
mod preview;
mod status;
pub mod tool;
pub use preview::{Frame, Preview, Selection};
pub(super) use status::Details;

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use sb_contract::{
    event::{ViewChange, ViewChanged},
    Event, Part, Project, Registry, Result, TaskContext,
};
use sb_render::editor;
use sb_render::presenter::ViewportId;
use sb_render::viewport_host::{Stage, ViewportHandles};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::Scene;
use status::Page;

#[derive(Default)]
struct Views {
    previews: HashMap<ViewportId, (u32, Weak<Preview>)>,
    revision: u64,
}
impl Part for Views {}

pub fn attach(project: &mut Project, id: ViewportId, view: u32, preview: &Arc<Preview>) {
    let views = &mut project.parts.get_or_default::<Views>().previews;
    views.retain(|_, (_, previous)| previous.strong_count() != 0);
    views.insert(id, (view, Arc::downgrade(preview)));
}

/// Incremented when a new, changed, or deleted GPARAM has reached the VFS.
/// A preview opened after a save must also use the latest file catalog.
pub fn revision(project: &Project) -> u64 {
    project.parts.get::<Views>().map_or(0, |v| v.revision)
}

/// Notify just the views that can be using saved GPARAM files. Rebuilding
/// the banks belongs to the worker, never the publisher or the drawing thread.
pub fn invalidate(project: &mut Project) {
    if let Ok(files) = super::light_files::SharedLight::of(project) {
        files.forget_saved();
    }
    let views = project.parts.get_or_default::<Views>();
    views.revision = views.revision.wrapping_add(1);
    let active: Vec<_> = views
        .previews
        .values()
        .filter_map(|(view, preview)| Some((*view, preview.upgrade()?.stage.options.editor)))
        .collect();
    for (view, editor) in active {
        project.emit(Event::ViewChanged(ViewChanged {
            project: project.id,
            editor: editor.to_owned(),
            view,
            change: ViewChange::Filter,
        }));
    }
    if let Ok(maps) = project.parts.get::<super::Views>() {
        for &view in maps.open.keys() {
            if super::tools::scene(project, view).is_ok() {
                crate::session::emit(project, view, ViewChange::Filter);
            }
        }
    }
}

pub(super) fn register(r: &mut Registry) {
    r.query("map/viewport/rendering", status);
    r.task("map/viewport/inspect-lighting", inspect);
    r.query("map/viewport/meter", meter);
}

#[derive(Deserialize, TS)]
struct InspectLighting {
    viewport: ViewportId,
    map: String,
}

/// Reading GPARAMs may require opening an archive. Do this on a worker, with
/// the same immutable input snapshot the scene used to choose the main file.
fn inspect(cx: TaskContext, args: InspectLighting) -> Result<Option<Page>> {
    let scene = cx.read(|project| editor::state::<Scene>(project, args.viewport))?;
    let mut loader = scene.loading.lock();
    cx.check()?;
    let Some(environment) = loader.environment.inspect(&args.map) else { return Ok(None) };
    cx.check()?;
    Ok(Some(Page::of(&scene.stage, &environment)))
}

fn status(project: &Project, id: ViewportId) -> Result<Page> {
    editor::check_open(project, id)?;
    if let Ok(scene) = editor::state::<Scene>(project, id) {
        let drawn = scene.drawn.read();
        let mut page = Page::of(&scene.stage, &drawn.environment);
        (page.in_range, page.shaded) = *scene.lamp_counts.lock();
        page.draw_selected = drawn.selected.iter().find_map(|id| page.details.by_part.get(id).copied());
        page.collision_file = drawn.selected.iter().find_map(|id| {
            let item = &drawn.objects.get(id)?.item;
            let area = page.details.areas.get(&item.map)?;
            let sub = item.scene_sub?.max(0);
            if sub > 99 {
                return None;
            }
            let file = format!("{area}_{sub:02}00");
            page.details.files.contains(&file).then_some(file)
        });
        return Ok(page);
    }
    if let Some(preview) = project
        .parts
        .get::<Views>()
        .ok()
        .and_then(|views| views.previews.get(&id))
        .and_then(|(_, preview)| preview.upgrade())
    {
        return Ok(preview.status());
    }
    Ok(Page::default())
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct Meter {
    ev: f32,
    target: f32,
    mean_log: f32,
    settled: bool,
}

fn meter(project: &Project, id: ViewportId) -> Result<Option<Meter>> {
    editor::check_open(project, id)?;
    let viewport = project.shared.get::<ViewportHandles>().get(id);
    Ok(viewport.and_then(|v| v.exposure()).map(|r| Meter {
        ev: r.ev,
        target: r.target_ev,
        mean_log: r.mean_log,
        settled: r.settled(),
    }))
}

fn game(stage: &Stage) -> String {
    stage.options.game.to_string()
}
