//! A single offscreen scene per run. Read open models under the project
//! lock and do all loading, drawing and file writes off the editor thread.
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use ed_map::scene::rendering::{Frame, Preview};
use sb_assets::flver::flver2::Flver2;
use sb_contract::{AppError, ErrorCode, Result, TaskContext};
use sb_edit::Edit;
use sb_render::{
    capture::reference::{ReferenceScene, View},
    editor::Assets,
    resources::{AccessLevel, Container, LoadContext, Source},
    viewport_host::ViewportOptions,
};
use sb_settings::ViewportSettings;

use super::{
    files::Folder,
    output::{Run, SnapshotReport, SnapshotResult},
    sets::{SnapshotEntry, SnapshotPlan},
};
use crate::model_core::{self, ModelBank, ModelContainer};

fn meshes(entry: &SnapshotEntry, model: &Flver2) -> Result<Option<Vec<usize>>> {
    let Some(material) = &entry.material else { return Ok(None) };
    let selected: Vec<usize> = if let Some(indices) = &entry.meshes {
        indices.iter().filter_map(|&index| usize::try_from(index).ok()).filter(|&i| i < model.meshes.len()).collect()
    } else {
        model
            .meshes
            .iter()
            .enumerate()
            .filter_map(|(index, mesh)| {
                let m = model.materials.get(mesh.material_index as usize)?;
                let file = m.mtd.rsplit(['\\', '/']).next()?;
                let stem = file.rsplit_once('.').map_or(file, |(name, _)| name);
                stem.eq_ignore_ascii_case(material).then_some(index)
            })
            .collect()
    };
    if selected.is_empty() {
        return Err(AppError::not_found(format!("no mesh uses {material}")));
    }
    Ok(Some(selected))
}

struct Renderer<'a> {
    source: model_core::Source,
    assets: Arc<Assets>,
    viewport: ViewportSettings,
    scene: ReferenceScene,
    frame: Frame,
    cx: &'a TaskContext,
}

impl<'a> Renderer<'a> {
    fn new(cx: &'a TaskContext, source: model_core::Source, plan: &SnapshotPlan) -> Result<Self> {
        let game = source.game();
        let mut viewport = source.settings.viewport.clone();
        viewport.Viewport_Render_Mode = plan.render_mode;
        viewport.Viewport_Camera_FOV = plan.fov;
        viewport.Viewport_Post_Taa = false;
        let assets = Assets::acquire(cx)?;
        // Only the private render settings change. Mesh settings remain the project's.
        assets.settings(&source.settings.viewport);
        let options = ViewportOptions {
            editor: "model",
            game,
            grids: Some(sb_viewport::GridEditor::Model),
            lights: Preview::lights(game),
        };
        let scene = ReferenceScene::new(cx, &assets, options);
        let mut frame = Frame::default();
        if !plan.oracle {
            let preview = Preview::new(scene.stage(), &assets);
            preview.sync(cx, false, None)?;
            frame.refresh(&preview);
        }
        Ok(Self { source, assets, viewport, scene, frame, cx })
    }

    fn load(
        &self,
        entry: &SnapshotEntry,
        result: &mut SnapshotResult,
    ) -> Result<(ModelContainer, String, Arc<Flver2>)> {
        let container = self.cx.read(|p| {
            p.parts
                .get::<ModelBank>()?
                .containers()
                .find(|c| c.name.eq_ignore_ascii_case(&entry.container))
                .cloned()
                .ok_or_else(|| AppError::not_found("container not found"))
        })?;
        let requested = entry.model.as_deref().filter(|s| !s.is_empty());
        let names = model_core::model_names(&self.source, &container)?;
        let name = names
            .into_iter()
            .find(|n| requested.is_none_or(|want| want.eq_ignore_ascii_case(n)))
            .ok_or_else(|| AppError::not_found("model not found in container"))?;
        let current = self.cx.read(|p| {
            Ok(p.parts.get::<ModelBank>()?.find(container.id, &name).map(|doc| {
                result.dirty = p.documents().is_unsaved(doc.id);
                doc.flver().clone()
            }))
        })?;
        let model = match current {
            Some(live) => live,
            None => Arc::new(model_core::read_flver(&self.source, &container, &name)?.1),
        };
        result.model = Some(name.clone());
        Ok((container, name, model))
    }

    fn one(&mut self, run: &Run<'_>, index: usize, plan: &SnapshotPlan, result: &mut SnapshotResult) -> Result<()> {
        let entry = &plan.entries[index];
        let (container, name, flver) = self.load(entry, result)?;
        let material = meshes(entry, &flver)?;
        self.cx.check()?;
        let pool = self.assets.resources.new_pool("Model snapshots", false);
        let context = LoadContext {
            pool: pool.clone(),
            source: Source {
                name: name.clone(),
                entry: name.clone(),
                container: Container::Project(container.path.clone()),
                order: 0,
            },
            access: AccessLevel::Drawing,
            connect_collision: false,
            compendium: None,
        };
        let model = self.assets.models.edited(&flver, &context).map_err(|e| AppError::invalid(e.to_string()))?;
        let textures = crate::scene::textures(&container, &name, &context, &self.source.settings);
        let deadline = Instant::now() + Duration::from_secs(120);
        while !textures.wait(Duration::from_millis(40)) || self.assets.resources.is_loading() {
            self.cx.check()?;
            if Instant::now() >= deadline {
                return Err(AppError::refused("texture load timed out"));
            }
            if self.assets.resources.is_loading() {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        self.cx.message(format!("Rendering {} ({}/{})", entry.container, index + 1, plan.entries.len()));
        let capture = self.scene.render(
            self.cx,
            &model,
            View {
                size: plan.size,
                settings: &self.viewport,
                yaw: entry.yaw,
                pitch: entry.pitch,
                time: plan.time,
                material: material.as_deref(),
                surroundings: self.frame.surroundings(),
            },
        )?;
        self.cx.check()?;
        run.save(index, &name, material.as_deref().unwrap_or_default(), capture)
    }
}

pub(super) fn run(
    cx: &TaskContext,
    source: model_core::Source,
    root: &Path,
    plan: &SnapshotPlan,
) -> Result<SnapshotReport> {
    cx.title(if plan.oracle { "Material comparison" } else { "Model render snapshots" });
    cx.progress(0, plan.entries.len())?;
    // Reserve before the potentially slow device setup. Only rotate a
    // successful run's files once the renderer is ready to start.
    let root = Folder::reserve(root, &plan.game)?;
    let mut renderer = Renderer::new(cx, source, plan)?;
    cx.check()?;
    let run = Run::begin(root, plan)?;
    let mut results = Vec::new();
    for (index, entry) in plan.entries.iter().enumerate() {
        cx.message(format!("Loading {} ({}/{})", entry.container, index + 1, plan.entries.len()));
        let mut result = SnapshotResult {
            container: entry.container.clone(),
            model: entry.model.clone(),
            image: entry.output.clone(),
            outcome: "ok".into(),
            dirty: false,
        };
        if let Err(error) = renderer.one(&run, index, plan, &mut result) {
            if error.code == ErrorCode::Cancelled {
                run.finish(results, false, &renderer.viewport)?;
                return Err(error);
            }
            tracing::warn!(model=%entry.container,%error,"Model snapshot failed");
            result.outcome = error.message;
        }
        results.push(result);
        if let Err(error) = cx.progress(index + 1, plan.entries.len()) {
            run.finish(results, false, &renderer.viewport)?;
            return Err(error);
        }
    }
    run.finish(results, true, &renderer.viewport)
}
