//! Private camera overrides and a bounded render queue. An editor may
//! have a mounted panel already. If not, own a disconnected lease only
//! for this request and release it on every exit path.
mod camera;
mod catalog;
mod editor_catalog;
mod geometry;
mod live;

use super::super::{captures, editors, Reply};
use super::*;
use camera::{number, Orbit};
use geometry::{render_map, render_model};
use live::{
    render_animation, render_behavior, render_cutscene, render_facegen, render_fx, render_gparam, render_lua,
    render_projectile, render_time_act,
};
use parking_lot::{Mutex, MutexGuard};
use sb_contract::AppError;
use sb_render::{
    capture::CaptureRequest,
    editor,
    presenter::{ViewportId, Viewports},
    viewport_host::ViewportHandles,
};
use sb_settings::Settings;
use sb_viewport::BoundingBox;
use std::time::{Duration, Instant};

fn tools(name: &str) -> Vec<Tool> {
    editor_catalog::tools().into_iter().filter(|t| t.name == name).collect()
}
pub(super) fn register(r: &mut Registry) {
    Group::new("maps", || tools("render_map")).register(r);
    Group::new("models", || tools("render_model")).register(r);
    Group::new("gparams", || tools("render_gparam")).register(r);
    Group::new("behaviors", || tools("render_behavior")).register(r);
    Group::new("timeacts", || tools("render_time_act")).register(r);
    Group::new("lua", || tools("render_lua")).register(r);
    Group::new("views", catalog::tools)
        .when(|p| {
            editors::is_ready(p, "fx")
                || editors::is_ready(p, "cutscenes")
                || p.parts.get::<ed_animation::bank::AnimationBank>().is_ok()
                || p.parts.get::<ed_facegen::facegen_core::FaceView>().is_ok()
                || p.parts.get::<ed_projectile::projectile_sim::Simulator>().is_ok()
        })
        .register(r);
}

// Playback preparation and cleanup must not overlap another MCP
// playback request, even when neither panel has a connected canvas.
static BUSY: Mutex<()> = Mutex::new(());
const TIMEOUT: Duration = Duration::from_secs(180);

struct Capture<'a> {
    _turn: MutexGuard<'static, ()>,
    c: &'a ToolCall,
    project: ProjectId,
    cx: TaskContext,
    size: [u32; 2],
    orbit: Orbit,
    preset: Option<sb_viewport::ViewportCamera>,
    /// Keep the pose and FOV supplied by a cutscene on the render thread.
    owner_camera: bool,
    start: Instant,
}

impl<'a> Capture<'a> {
    fn new(c: &'a ToolCall) -> ToolResult<Self> {
        let project = c.project()?;
        captures::check_save(c)?;
        let size = [c.integer("width").clamp(64, 2048) as u32, c.integer("height").clamp(64, 2048) as u32];
        let orbit = Orbit::read(c)?;
        let start = Instant::now();
        let turn = loop {
            if let Some(guard) = BUSY.try_lock_for(Duration::from_millis(50)) {
                break guard;
            }
            poll(c, start)?;
        };
        poll(c, start)?;
        c.read_at(project, |_| Ok(()))?;
        let request = c.turn.clone();
        let cx = TaskContext::detached_with_cancel(c.host(), Some(project), move || {
            request.is_cancelled() || start.elapsed() >= TIMEOUT
        });
        Ok(Self { _turn: turn, c, project, cx, size, orbit, preset: None, owner_camera: false, start })
    }

    fn read<T>(&self, f: impl FnOnce(&Project) -> ToolResult<T>) -> ToolResult<T> {
        poll(self.c, self.start)?;
        self.c.read_at(self.project, f)
    }

    fn lease(
        &self,
        editor: &'static str,
        view: u32,
        open: impl FnOnce(&TaskContext, u32) -> sb_contract::Result<ViewportId>,
    ) -> ToolResult<Lease> {
        let mounted = self.read(|p| Ok(editor::lookup(p, editor, view).ok()))?;
        let id = match mounted {
            Some(id) => id,
            None => {
                self.c.progress("Opening the viewport", None);
                open(&self.cx, view)
                    .map_err(|err| ToolError::new(format!("The {editor} viewport could not open. {}", err.message)))?
            }
        };
        let lease = Lease { cx: self.cx.clone(), editor, view, id, owned: mounted.is_none() };
        self.read(|p| lease.check(p))?;
        Ok(lease)
    }

    fn render(
        &self,
        lease: &Lease,
        bounds: Option<BoundingBox>,
        info: impl FnOnce(&Project) -> ToolResult<Value>,
        validate: impl Fn(&Project) -> ToolResult<()>,
    ) -> ToolResult<Reply> {
        let check = |p: &Project| {
            lease.check(p)?;
            validate(p)
        };
        self.read(check)?;
        let shared = self.cx.shared();
        let handle = shared.get::<ViewportHandles>().get(lease.id).ok_or_else(closed)?;
        let mut camera = self.preset.clone().unwrap_or_else(|| handle.camera());
        let settings = shared.get::<Settings>();
        let placed = self.orbit.place(&mut camera, self.size, bounds, &settings.viewport, lease.editor, lease.owned)?;
        let request = CaptureRequest {
            size: self.size,
            camera: (!self.owner_camera && (placed || self.preset.is_some())).then_some(camera),
            orbit: self.orbit.relative(bounds),
            hide_helpers: self.c.flag("hideHelpers").unwrap_or(true),
            stable: true,
            material: false,
        };
        self.c.progress("Rendering", None);
        let viewport = shared.get::<Viewports>().get(lease.id).ok_or_else(closed)?;
        let pending = viewport.capture(request).map_err(refused)?;
        let result = pending.wait_with(|| self.cx.check());
        // Reject a superseded seek before observing any fresh values in
        // the metadata. Check and read under the same project lock.
        let (shot, info) = self.read(|p| {
            check(p)?;
            Ok((result.map_err(refused)?, info(p)?))
        })?;
        captures::picture(self.c, self.project, Arc::new(shot.pixels), json!({"target":info,"settled":shot.settled}))
    }
}

fn poll(c: &ToolCall, start: Instant) -> ToolResult<()> {
    if c.is_cancelled() {
        return Err(ToolError::new("Capture cancelled."));
    }
    if start.elapsed() >= TIMEOUT {
        return Err(ToolError::new("The capture took too long. Something may still be loading. Try again."));
    }
    Ok(())
}
fn closed() -> ToolError {
    ToolError::new("The editor viewport closed or was replaced during capture. Try again.")
}

struct Lease {
    cx: TaskContext,
    editor: &'static str,
    view: u32,
    id: ViewportId,
    owned: bool,
}

impl Lease {
    fn check(&self, p: &Project) -> ToolResult<()> {
        if editor::lookup(p, self.editor, self.view).ok() != Some(self.id) {
            return Err(closed());
        }
        Ok(())
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        if self.owned {
            let _ = self.cx.uncancellable().edit(|p| editor::release(p, self.id));
        }
    }
}
