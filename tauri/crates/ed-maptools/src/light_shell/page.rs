//! Both tools follow the map view. An unloaded map remains a valid list
//! selection but cannot receive a new shell.
use ed_map::{
    entities::Role,
    scene,
    session::{self, MapSession, MapViews, OpenMap},
};
use sb_contract::{list::SelectMode, DocId, Project, ProjectType, Result};
use sb_fields::Value;
use sb_project::project_model::ProjectModel;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Deserialize, TS)]
pub(super) struct Inspect {
    view: u32,
    created: Option<Created>,
}
#[derive(Deserialize, TS)]
pub(super) struct Created {
    view: u32,
    map: DocId,
    object: u32,
    model: String,
}
impl Created {
    fn current(&self, map: &OpenMap) -> bool {
        map.id() == self.map
            && map.view() == self.view
            && map.entity(self.object).is_ok_and(|e| e.role() == Some(Role::MapPiece))
            && matches!(map.value(self.object,"ModelName"),Ok(Value::String(name)) if name.eq_ignore_ascii_case(&self.model))
    }
}
#[derive(Serialize, TS)]
pub(super) struct ShellPage {
    assets: bool,
    needs_instance: bool,
    loaded: Vec<String>,
    active: Option<ActiveMap>,
}
#[derive(Serialize, TS)]
struct ActiveMap {
    id: DocId,
    name: String,
    alias: String,
    part: Option<String>,
}

pub(super) fn page(p: &Project, args: Inspect) -> Result<ShellPage> {
    let bank = p.parts.get::<ProjectModel>()?;
    let session = p.parts.get::<MapSession>()?;
    let view = p.parts.get::<MapViews>()?.get(args.view)?;
    let maps = || session.maps().iter().filter(|map| map.view() == args.view);
    let selected = view.map().and_then(|name| maps().find(|map| map.name() == name));
    let active = selected
        .or_else(|| {
            if view.map().is_some() {
                return None;
            }
            view.objects().last().and_then(|&id| session.map_of(id).ok()).or_else(|| maps().next())
        })
        .map(|map| ActiveMap {
            id: map.id(),
            name: map.name().into(),
            alias: sb_maps::read::find_map(bank, map.name()).map(|x| x.alias).unwrap_or_default(),
            part: args
                .created
                .as_ref()
                .filter(|made| made.current(map))
                .map(|made| map.name_of(made.object).into_owned()),
        });
    Ok(ShellPage {
        assets: matches!(bank.descriptor.project_type, ProjectType::ER | ProjectType::NR),
        needs_instance: matches!(
            bank.descriptor.project_type,
            ProjectType::ER | ProjectType::NR | ProjectType::DS2 | ProjectType::DS2S
        ),
        loaded: maps().map(|map| map.name().to_owned()).collect(),
        active,
    })
}

pub(super) fn select(p: &mut Project, args: Created) -> Result<()> {
    let map = p.parts.get::<MapSession>()?.map(args.map)?;
    if !args.current(map) {
        return Err(super::stale());
    }
    session::select(p, args.view, &[args.object], SelectMode::Replace)?;
    if scene::stage(p, args.view).is_ok() {
        scene::frame(p, args.view, args.map, &[args.object])?;
    }
    Ok(())
}
