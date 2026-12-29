//! Selection commands used by the Contents menu, shortcuts and the Selection tool.
//! Object IDs come from the live view. The project lists keep names for compatibility with C#.
mod grid;
mod groups;
mod names;

use std::collections::HashSet;

use ed_map::entities::{find_field, Places, References, Role};
use ed_map::session::{select, EntityKind, MapSession, MapViews, OpenMap};
use sb_contract::list::SelectMode;
use sb_contract::{AppError, DocId, Project, ProjectType, Registry, Result};
use sb_fields::{Step, Value};
use sb_maps::query_core::{parse_number, value_text};
use sb_project::project_model::ProjectModel;
use serde::Deserialize;
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    r.edit("map/selection/expand", expand);
    r.query("map/selection/groups", groups::groups);
    r.edit("map/selection/group", groups::edit);
    r.edit("map/selection/grid", grid::snap);
    r.edit("map/selection/view", view_objects);
    r.task("map/selection/developer-names", names::apply);
}

#[derive(Deserialize, TS)]
struct Expand {
    view: u32,
    map: DocId,
    by: SelectionBy,
    #[serde(default)]
    commands: Vec<String>,
    #[serde(default)]
    any: bool,
}

#[derive(Deserialize, TS, PartialEq, Eq)]
enum SelectionBy {
    Commands,
    Type,
    Model,
    Ceremony,
    ReferencedCollision,
    ReferencingParts,
}

fn of_view(project: &Project, view: u32, map: DocId) -> Result<&OpenMap> {
    let map = project.parts.get::<MapSession>()?.map(map)?;
    if map.view() != view {
        return Err(AppError::invalid("This map belongs to another view"));
    }
    Ok(map)
}

fn expand(project: &mut Project, args: Expand) -> Result<u32> {
    let map = of_view(project, args.view, args.map)?;
    let selection = project.parts.get::<MapViews>()?.get(args.view)?.objects();
    let session = project.parts.get::<MapSession>()?;
    let selected = || selection.iter().filter_map(|&id| Some((session.map_of(id).ok()?, id)));
    let mut mode = SelectMode::Replace;
    let mut found = Vec::new();
    use SelectionBy::*;
    match args.by {
        Commands => {
            let places = Places::of(project, map);
            let commands: Vec<_> = args.commands.iter().map(|s| Command::parse(s)).collect::<Result<_>>()?;
            for &id in map.objects() {
                let mut tests = commands.iter().map(|c| c.test(project, map, &places, id));
                if (args.any && tests.any(|b| b)) || (!args.any && tests.all(|b| b)) {
                    found.push(id)
                }
            }
        }
        Type => {
            let class = |map: &OpenMap, id| map.fields(id).map(|obj| obj.object_type().name.to_string());
            let types: HashSet<_> = selected().filter_map(|(m, id)| class(m, id)).collect();
            for &id in map.objects() {
                if class(map, id).is_some_and(|name| types.contains(&name)) {
                    found.push(id)
                }
            }
        }
        Model => {
            let model = |map: &OpenMap, id| {
                map.value(id, "ModelName").ok()?.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
            };
            let models: HashSet<_> = selected().filter_map(|(m, id)| model(m, id)).collect();
            for &id in map.objects() {
                if model(map, id).is_some_and(|name| models.contains(&name)) {
                    found.push(id)
                }
            }
        }
        Ceremony => {
            if project.parts.get::<ProjectModel>()?.descriptor.project_type != ProjectType::DS3 {
                return Err(AppError::invalid("Ceremonies are specific to Dark Souls III"));
            }
            let Some(layer) = selected().next().and_then(|(m, id)| m.value(id, "MapStudioLayer").ok()) else {
                return Ok(0);
            };
            for &id in map.objects() {
                if map.value(id, "MapStudioLayer").as_ref().ok() == Some(&layer) {
                    found.push(id)
                }
            }
        }
        ReferencedCollision | ReferencingParts => {
            let Some((map, id)) = selected().next() else { return Ok(0) };
            let entity = map.entity(id)?;
            mode = SelectMode::Add;
            let references = References::of(map);
            if args.by == ReferencingParts && entity.role() == Some(Role::Collision) {
                found.extend_from_slice(references.to(id))
            }
            if args.by == ReferencedCollision
                && entity.kind() == EntityKind::Part
                && !matches!(entity.role(), Some(Role::Collision | Role::ConnectCollision))
            {
                let mut seen = HashSet::new();
                for &target in references.from(id).iter().flat_map(|r| &r.targets) {
                    if map.entity(target)?.role() == Some(Role::Collision) && seen.insert(target) {
                        found.push(target)
                    }
                }
            }
        }
    }
    if args.by == Commands || !selection.is_empty() {
        select(project, args.view, &found, mode)?
    }
    Ok(found.len() as u32)
}

/// Each condition owns its negation. In particular an inverted first line doesn't invert later lines.
struct Command<'a> {
    invert: bool,
    test: Test<'a>,
}
enum Test<'a> {
    Name(String),
    Property { field: &'a str, index: Option<usize>, op: &'a str, value: &'a str },
}
impl<'a> Command<'a> {
    fn parse(text: &'a str) -> Result<Self> {
        let text = text.trim();
        let invert = text.starts_with('!');
        let text = text.strip_prefix('!').unwrap_or(text).trim();
        let invalid = || AppError::invalid("Use prop:Field = value, prop:Field[index] ~ text, < or >");
        let test = if let Some(expr) = text.strip_prefix("prop:") {
            let (field, tail) = expr.trim().split_once(char::is_whitespace).ok_or_else(invalid)?;
            let (op, value) = tail.trim_start().split_once(char::is_whitespace).ok_or_else(invalid)?;
            if !matches!(op, "=" | "~" | "<" | ">") {
                return Err(invalid());
            }
            let (field, index) = match field.split_once('[') {
                Some((field, index)) => {
                    (field, Some(index.strip_suffix(']').and_then(|s| s.parse().ok()).ok_or_else(invalid)?))
                }
                None => (field, None),
            };
            Test::Property { field, index, op, value: value.trim() }
        } else {
            Test::Name(text.strip_prefix("name:").unwrap_or(text).trim().to_lowercase())
        };
        Ok(Self { test, invert })
    }

    fn test(&self, project: &Project, map: &OpenMap, places: &Places<'_>, id: u32) -> bool {
        let matched = match &self.test {
            Test::Name(part) => {
                let matches = |name: &str| !name.trim().is_empty() && name.to_lowercase().contains(part);
                matches(&places.name(id)) || places.alias(project, id).is_some_and(|name| matches(&name))
            }
            Test::Property { field, index, op, value } => {
                let read = || {
                    let object = map.fields(id)?;
                    let mut path = find_field(object, field)?;
                    if let Some(i) = index {
                        path = path.child(Step::Index(*i))
                    }
                    path.get(object).ok()
                };
                read().filter(|v| !matches!(v, Value::Null)).is_some_and(|v| {
                    let current = value_text(&v);
                    match *op {
                        "=" => current.to_lowercase() == value.to_lowercase(),
                        "~" => current.to_lowercase().contains(&value.to_lowercase()),
                        "<" | ">" => parse_number(&current).zip(parse_number(value)).is_some_and(|(a, b)| {
                            if *op == "<" {
                                a < b
                            } else {
                                a > b
                            }
                        }),
                        _ => false,
                    }
                })
            }
        };
        matched != self.invert
    }
}

#[derive(Deserialize, TS)]
struct ViewObjects {
    view: u32,
    map: DocId,
    objects: Vec<u32>,
    command: ViewAction,
}

#[derive(Deserialize, TS, PartialEq, Eq)]
enum ViewAction {
    Frame,
    Pull,
    Show,
    Hide,
    Flip,
}

fn view_objects(project: &mut Project, args: ViewObjects) -> Result<Option<sb_contract::Changes>> {
    use sb_edit::Edit;
    use ViewAction::*;
    if args.objects.is_empty() {
        return Ok(None);
    }
    if args.command == Pull {
        project.take_back()?
    }
    let map = of_view(project, args.view, args.map)?;
    for &id in &args.objects {
        map.entity(id)?;
    }
    match args.command {
        Frame => ed_map::scene::frame(project, args.view, args.map, &args.objects)?,
        Pull => {
            let camera = ed_map::scene::stage(project, args.view)?.viewport.camera().transform;
            let distance = project.shared.get::<sb_settings::Settings>().map_editor.Toolbar_Move_to_Camera_Offset;
            let point = camera.position + sb_io::Vector3::UNIT_Z.rotate(camera.rotation) * distance;
            let change = ed_map::actions::move_to_point(project, &args.objects, None, point)?;
            return change.map(|step| step.run(project)).transpose();
        }
        Hide | Show | Flip => {
            let visible = (args.command != Flip).then_some(args.command == Show);
            ed_map::page::set_objects_visible(project, args.view, &args.objects, visible)?;
        }
    }
    Ok(None)
}
