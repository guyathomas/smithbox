//! Each change is checked against the source and (when open) target
//! revisions. Never let an old candidate list write to a reopened map.
use super::*;
use crate::{
    actions::{self, NewGroups},
    session::{load_map, LoadOptions},
};
use sb_settings::Localization;

#[derive(Deserialize, TS)]
pub(super) struct InspectTarget {
    stamp: Stamp,
    name: String,
}
#[derive(Serialize, TS)]
pub(super) struct TargetCheck {
    problem: Option<String>,
    destination: Option<Destination>,
}

pub(super) fn target(project: &Project, args: InspectTarget) -> Result<TargetCheck> {
    let map = args.stamp.check(project)?;
    connections::solid(map, args.stamp.object)?;
    let problem = connects::problem_with(map, &args.name, &project.shared.get::<Localization>());
    let destination = connects::numbers_for(&args.name)
        .and_then(connects::target_name)
        .filter(|_| problem.is_none())
        .map(|name| Destination::of(project, name))
        .transpose()?;
    Ok(TargetCheck { problem, destination })
}

#[derive(Deserialize, TS)]
#[serde(tag = "kind")]
enum Change {
    Create { name: String },
    Match,
    MatchAll,
    Load,
    Return { collision: u32 },
    Copy { collision: u32 },
}
#[derive(Deserialize, TS)]
pub(super) struct EditConnection {
    stamp: Stamp,
    change: Change,
}
#[derive(Serialize, TS)]
pub(super) struct Created {
    view: u32,
    object: u32,
}

fn create(project: &mut Project, collision: u32, target: &str) -> Result<Option<Created>> {
    let Some(added) = connects::create_connect(project, collision, target)? else { return Ok(None) };
    let object = *added.objects.first().ok_or_else(stale)?;
    let view = project.parts.get::<MapSession>()?.map_of(collision)?.view();
    added.step.run(project)?;
    Ok(Some(Created { view, object }))
}

pub(super) fn change(project: &mut Project, args: EditConnection) -> Result<Option<Created>> {
    project.take_back()?;
    let EditConnection { stamp, change } = args;
    let map = stamp.check(project)?;
    let object = stamp.object;
    let step = match change {
        Change::Create { name } => {
            connections::solid(map, object)?;
            return create(project, object, &name);
        }
        Change::MatchAll => {
            let details = connections::collision(project, map, object)?;
            let ids: Vec<_> = details.connections.iter().filter(|c| c.mismatch).map(|c| c.object).collect();
            if ids.is_empty() {
                return Ok(None);
            }
            connects::fit_to_collision(project, &ids, object)?
        }
        Change::Match => {
            let info = connections::connection(project, map, stamp)?;
            let collision = info.collision.ok_or_else(stale)?;
            if !info.mismatch {
                return Ok(None);
            }
            connects::fit_to_collision(project, &[object], collision)?
        }
        Change::Load => {
            let name = destination_name(project, map, object)?.ok_or_else(stale)?;
            let target = Destination::of(project, name)?;
            if !target.exists || target.loaded.is_some() {
                return Err(stale());
            }
            load_map(project, stamp.view, &target.name, LoadOptions::default())?;
            return Ok(None);
        }
        Change::Return { collision } | Change::Copy { collision } => {
            let info = connections::connection(project, map, stamp)?;
            let back = info.reciprocal.ok_or_else(stale)?;
            let pick = back
                .candidates
                .as_deref()
                .unwrap_or_default()
                .iter()
                .find(|c| c.object == collision)
                .ok_or_else(stale)?;
            let target = project.parts.get::<MapSession>()?.map(stamp.target.ok_or_else(stale)?.0)?;
            if let Change::Return { .. } = change {
                let name = map.name().to_owned();
                return create(project, collision, &name);
            }
            let groups = connections::ground(connections::solid(target, collision)?);
            if !pick.has_groups || groups == [0; 8] {
                return Err(AppError::refused("The target collision does not show any groups"));
            }
            let field = NewGroups { object, path: "DisplayGroupStruct".parse()?, groups: groups.to_vec() };
            actions::set_groups(project, vec![field])?
        }
    };
    if let Some(step) = step {
        step.run(project)?;
    }
    Ok(None)
}
