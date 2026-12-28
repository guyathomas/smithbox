//! Make a closed, shadow-only light shell. As in LightShellTool the new file
//! is a permanent project asset. Only the new MSB part belongs to map undo.
mod black;
mod flags;
mod material;
mod model;
mod naming;
#[cfg(test)]
mod oracle;
mod page;
mod texture;

use crate::{
    collision::create::parts::{self, Place},
    point_shape::{self, Owner, Snapshot},
    transfer::map_pieces,
};
use ed_map::{
    entities::Role,
    session::{MapSession, OpenMap},
};
use model::Shell;
use naming::{ShellOptions, Template};
use sb_collision::naming::Naming;
use sb_containers::ReadOptions;
use sb_contract::{AppError, DocId, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_io::Vector3;
use sb_project::{
    locators::models,
    project_model::{containers_game, read_options, FileData, ProjectModel},
    vfs::VfsPath,
};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use texture::Texture;
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    r.query("map/light-shell/supported", |p, (): ()| {
        Ok(naming::supported(p.parts.get::<ProjectModel>()?.descriptor.project_type))
    });
    r.query("map/light-shell/page", page::page);
    r.edit("map/light-shell/select", page::select);
    r.query("map/light-shell/options", options);
    r.task("map/light-shell/create", create);
}

#[derive(Deserialize, TS)]
struct ShellTarget {
    view: u32,
    map: DocId,
    number: Option<String>,
}

fn stale() -> AppError {
    AppError::conflict("The map or light shell changed. Review it before creating the part.")
}

impl ShellTarget {
    fn open<'a>(&self, p: &'a Project) -> Result<&'a OpenMap> {
        let map = p.parts.get::<MapSession>()?.map(self.map)?;
        if map.view() != self.view {
            return Err(stale());
        }
        Ok(map)
    }
}
fn options(p: &Project, target: ShellTarget) -> Result<ShellOptions> {
    let map = target.open(p)?;
    Ok(naming::plan(p.parts.get()?, map.name(), target.number)?.0)
}

#[derive(Deserialize, TS)]
struct CreateShell {
    target: ShellTarget,
    stem: String,
    version: u32,
}
#[derive(Serialize, TS)]
struct ShellResult {
    path: String,
    template: Template,
    model: String,
    object: u32,
    triangles: usize,
    texture: Texture,
}

struct Plan {
    target: ShellTarget,
    changes: u64,
    shape: Snapshot,
    place: Place,
    bank: ProjectModel,
    folder: String,
    stem: String,
    model: String,
    texture: Option<String>,
    candidates: Vec<Template>,
}
impl Plan {
    fn new(p: &Project, args: CreateShell) -> Result<Self> {
        let map = args.target.open(p)?;
        let bank = p.parts.get::<ProjectModel>()?.clone();
        let number = args.target.number.clone().ok_or_else(|| AppError::invalid("A light shell number is required"))?;
        let (choice, candidates) = naming::plan(&bank, map.name(), Some(number))?;
        let model = choice.model.ok_or_else(|| AppError::invalid(format!("Use exactly {} digits", choice.digits)))?;
        if choice.used {
            return Err(AppError::conflict("The requested map piece already exists"));
        }
        if choice.stem.as_ref() != Some(&args.stem) {
            return Err(stale());
        }
        let shape = point_shape::snapshot(p, args.target.view, Owner::LightShell)?;
        if shape.version != args.version {
            return Err(stale());
        }
        let origin = *shape.points.first().ok_or_else(|| AppError::invalid("Place a light shell outline first"))?;
        let place = Place::root(p, map, Some(origin))?;
        Ok(Self {
            target: args.target,
            changes: map.changes(),
            shape,
            place,
            bank,
            folder: choice.asset_map,
            stem: args.stem,
            model,
            texture: choice.texture,
            candidates,
        })
    }

    fn verify(&self, p: &Project) -> Result<()> {
        let map = self.target.open(p)?;
        self.shape.verify(p)?;
        if self.changes != map.changes() || Place::root(p, map, Some(self.shape.points[0]))?.world != self.place.world {
            return Err(stale());
        }
        let bank = p.parts.get::<ProjectModel>()?;
        if map_pieces(bank, &self.folder).any(|e| e.name.eq_ignore_ascii_case(&self.stem)) {
            return Err(AppError::conflict("The requested map piece already exists"));
        }
        Ok(())
    }

    fn triangles(&self) -> Result<Vec<Vector3>> {
        let (vertices, faces) = self.shape.geometry()?;
        let local = self.place.world.invert().ok_or_else(stale)?;
        let vertices: Vec<_> = vertices.into_iter().map(|v| v.transform(&local)).collect();
        faces.into_iter().flatten().map(|i| vertices.get(i as usize).copied().ok_or_else(stale)).collect()
    }

    fn open(&self, cx: &TaskContext, options: &ReadOptions) -> Result<Opened> {
        let mut fallback = None;
        for template in &self.candidates {
            cx.check()?;
            let Some(path) = template.path(&self.bank) else { continue };
            let try_open = || -> Result<Option<Opened>> {
                let bytes = self.bank.files.fs().read(&path)?;
                let Some(shell) = Shell::open(&bytes, options)? else { return Ok(None) };
                let (_, ext) =
                    path.file_name().split_once('.').ok_or_else(|| AppError::invalid("Missing map piece extension"))?;
                let target = models::map_piece(&self.bank, &self.folder, &self.stem)
                    .container(&self.bank)
                    .ok_or_else(|| AppError::invalid("This map has no models"))?
                    .parent()
                    .join(&format!("{}.{ext}", self.stem))?;
                Ok(Some(Opened { template: template.clone(), shell, bytes, target }))
            };
            match try_open() {
                Ok(Some(opened)) if template.vanilla || opened.shell.plain => return Ok(opened),
                Ok(Some(opened)) if fallback.is_none() => fallback = Some(opened),
                Err(e) => tracing::warn!("Skipping {path} for shell template: {e}"),
                _ => (),
            }
        }
        fallback.ok_or_else(|| AppError::not_found(format!("No suitable map piece template in {}", self.folder)))
    }
}

struct Opened {
    template: Template,
    shell: Shell,
    bytes: std::sync::Arc<[u8]>,
    target: VfsPath,
}

fn create(cx: TaskContext, args: CreateShell) -> Result<ShellResult> {
    let plan = cx.read(|p| Plan::new(p, args))?;
    let game = containers_game(plan.bank.descriptor.project_type)?;
    let options = read_options(game, &cx.shared().get::<Settings>());
    let triangles = plan.triangles()?;
    let Opened { template, shell, bytes, target } = plan.open(&cx, &options)?;
    if plan.bank.files.fs().exists(&target) {
        return Err(AppError::conflict(format!("{target} already exists")));
    }
    let mut texture = texture::prepare(&cx, &plan.bank, &options, &plan.folder, plan.texture.as_deref())?;
    let stage = |shell: Shell, albedo: Option<&str>| {
        let bytes = shell.build(&triangles, &template.stem, &plan.stem, &template.map, &plan.folder, albedo)?;
        plan.bank.files.stage_new(&target, &bytes)
    };
    let using_black = texture.albedo().is_some();
    let mut file = stage(shell, texture.albedo())?;
    cx.check()?;
    texture.save(&cx, |p| plan.verify(p))?;
    // A failed paired save or stale binder must not leave a missing texture reference.
    if using_black && texture.albedo().is_none() {
        file = stage(Shell::open(&bytes, &options)?.ok_or_else(stale)?, None)?;
    }
    cx.uncancellable().edit(|p| {
        plan.verify(p)?;
        let texture = texture.finish(p)?;
        let map = plan.target.open(p)?;
        let part = parts::prepare(map, Naming::new(game), &plan.model, plan.place, Role::MapPiece, flags::shadow_only)?;
        let added = parts::add(p, map, part, plan.place)?;
        let object = *added.objects.first().ok_or_else(stale)?;
        let bank = p.parts.get_mut::<ProjectModel>()?;
        if bank.locator.find(&target).is_some() {
            return Err(stale());
        }
        let entry = FileData {
            name: plan.stem,
            path: target.clone(),
            extension: target.file_name().split('.').nth(1).unwrap_or_default().to_ascii_lowercase().into(),
            archive: bank.files.root().file_name().unwrap_or_default().to_string_lossy().as_ref().into(),
            is_added: true,
        };
        file.commit()?;
        bank.locator.add(vec![entry.into()]);
        p.update_unsaved();
        added.step.run(p)?;
        Ok(ShellResult {
            object,
            model: plan.model,
            path: target.to_string(),
            template,
            triangles: triangles.len() / 3,
            texture,
        })
    })
}
