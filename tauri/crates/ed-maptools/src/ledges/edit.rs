use super::*;
pub(super) use ed_model::edge::fields::xyz;
use ed_model::edge::fields::{problems, vector, wire, Problem, Row};
use sb_viewport::BoundingBox;

#[derive(Serialize, TS)]
struct File {
    part: String,
    model: String,
    map: String,
    name: String,
    modified: bool,
    entries: Option<Vec<Row>>,
    issues: Vec<Problem>,
    selected: Option<usize>,
    picked: Option<(String, u8, usize)>,
    wire: Option<String>,
    params: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub(super) struct Stamp {
    view: u32,
    instance: u32,
    revision: u32,
}
#[derive(Serialize, TS)]
pub(super) struct Page {
    stamp: Stamp,
    mode: Mode,
    drawing: bool,
    file: Option<File>,
    collisions: usize,
    ready: usize,
    surfaces: usize,
    message: Option<String>,
}

impl State {
    pub(super) fn page(&self, p: &Project, view: u32, instance: u32) -> Result<Page> {
        let file = if let Ok(c) = self.active() {
            let (params, wire) = wire(p, self.selected.and_then(|i| c.file.as_ref()?.edges.get(i)));
            Some(File {
                part: c.name.clone(),
                model: c.model.clone(),
                map: c.map_name.clone(),
                name: format!("{}_{}.edge.dcx", c.map_name, &c.model[1..]),
                modified: sekiro::edge_modified(p, c.map, &c.model)?,
                entries: c.file.as_ref().map(|f| f.edges.iter().map(Row::from).collect()),
                issues: problems(c.file.as_deref()),
                selected: self.selected,
                picked: self.picked().map(|h| (format!("{:?}", h.kind), h.points[0].point, h.points.len())),
                wire,
                params,
            })
        } else {
            None
        };
        Ok(Page {
            stamp: Stamp { view, instance, revision: self.revision },
            mode: self.mode,
            drawing: self.drawing.is_some(),
            file,
            collisions: self.parts.len(),
            ready: self.parts.iter().filter(|p| p.visible && p.geometry.is_some()).count(),
            surfaces: self.parts.iter().filter(|p| p.visible && p.surfaces.is_some()).count(),
            message: self.message.clone(),
        })
    }
    pub(super) fn replace(
        &mut self,
        p: &mut Project,
        view: u32,
        next: Edge,
        index: Option<usize>,
        title: &str,
    ) -> Result<()> {
        let part = self.active()?.clone();
        if !part.current(p)? {
            return Err(stale());
        }
        if part.file.as_deref() == Some(&next) {
            return Ok(());
        }
        p.take_back()?;
        if !part.current(p)? || !same(&part.surfaces, &scene::walls::edge_surfaces(p, view, part.id)) {
            return Err(stale());
        }
        sekiro::replace_edge(
            p,
            part.map,
            &part.model,
            Some(next),
            Description::new(format!("{title} ({})", part.model)),
        )?;
        self.refresh(p, view)?;
        self.select(index);
        Ok(())
    }

    fn change_entry(&mut self, p: &mut Project, view: u32, action: Action) -> Result<()> {
        let part = self.active()?;
        if matches!(action, Action::Create) {
            if part.file.is_some() {
                return Err(stale());
            }
            let next = part.editable()?;
            return self.replace(p, view, next, None, "Create EDGE file");
        }
        let before = part.content()?;
        let up = part.up();
        let (next, index, title) = match action {
            Action::Fix { issue } => {
                let problem = *edge::check(before).get(issue).ok_or_else(stale)?;
                let next = edge::fix(before, &problem, up);
                let index = next.edges.len().checked_sub(1).map(|last| last.min(problem.entry));
                (next, index, "Repair EDGE")
            }
            Action::FixAll => (edge::fix_all(before, up).0, None, "Repair EDGE"),
            _ => {
                let selected = self.selected.ok_or_else(invalid)?;
                let entry = *before.edges.get(selected).ok_or_else(invalid)?;
                let mut next = before.clone();
                let mut index = Some(selected);
                let title = match action {
                    Action::Frame => {
                        let mut points = vec![entry.v1, entry.v2];
                        if entry.r#type == EdgeType::Grapple && entry.v3 != Vector3::ZERO {
                            points.push(entry.v3);
                        }
                        let bounds = BoundingBox::from_points(points).ok_or_else(invalid)?.transform(&part.world);
                        let pad = Vector3::splat(p.shared.get::<Settings>().viewport.Viewport_Edge_Point_Size.max(0.5));
                        sb_render::editor::frame(
                            &scene::stage(p, view)?.viewport,
                            BoundingBox::new(bounds.min - pad, bounds.max + pad),
                        );
                        return Ok(());
                    }
                    Action::Set { row } => {
                        next.edges[selected] = row.into_entry()?;
                        "Edit EDGE entry"
                    }
                    Action::Pull { enabled } => {
                        next = edge::set_pull_point(before, selected, enabled, up);
                        "Change grapple pull point"
                    }
                    Action::Split { at } => {
                        next = edge::split(before, selected, at);
                        "Split EDGE segment"
                    }
                    Action::Duplicate => {
                        next.edges.insert(selected + 1, entry);
                        index = Some(selected + 1);
                        "Duplicate EDGE entry"
                    }
                    Action::Delete => {
                        next.edges.remove(selected);
                        index = next.edges.len().checked_sub(1).map(|last| last.min(selected));
                        "Delete EDGE entry"
                    }
                    Action::DeleteChain => {
                        next = edge::delete_chain(before, selected);
                        index = None;
                        "Delete EDGE chain"
                    }
                    Action::DeletePoint => {
                        next = edge::delete_point(before, self.picked().ok_or_else(invalid)?);
                        index = None;
                        "Delete EDGE point"
                    }
                    Action::Move { position } => {
                        next = edge::move_handle(before, self.picked().ok_or_else(invalid)?, vector(position)?);
                        "Move EDGE point"
                    }
                    _ => return Err(invalid()),
                };
                (next, index, title)
            }
        };
        self.replace(p, view, next, index, title)
    }
}

#[derive(Deserialize, TS)]
#[serde(tag = "kind")]
enum Action {
    Mode { mode: Mode },
    Create,
    Select { index: usize, point: Option<u8> },
    Place { position: [f32; 3] },
    Move { position: [f32; 3] },
    Finish,
    Set { row: Row },
    Frame,
    Pull { enabled: bool },
    Split { at: f32 },
    Duplicate,
    Delete,
    DeletePoint,
    DeleteChain,
    Fix { issue: usize },
    FixAll,
}
#[derive(Deserialize, TS)]
pub(super) struct Request {
    stamp: Stamp,
    action: Action,
}

pub(super) fn action(p: &mut Project, req: Request) -> Result<Page> {
    let Stamp { view, instance, revision } = req.stamp;
    let hook = existing(p, view).filter(|h| h.instance == instance).ok_or_else(stale)?;
    let mut s = hook.state.lock();
    s.refresh(p, view)?;
    if s.revision != revision {
        return Err(stale());
    }
    if s.stroke.dirty() {
        return Err(AppError::refused("Finish the current wall stroke first"));
    }
    match req.action {
        Action::Mode { mode } => {
            if mode == Mode::Off {
                capture::release(p, view, TOOL);
            } else {
                capture::take(p, view, TOOL, stop);
            }
            s.mode(mode);
        }
        Action::Finish => {
            s.clear_gesture();
            s.change();
        }
        Action::Select { index, point } => {
            let c = s.active()?;
            c.content()?.edges.get(index).ok_or_else(invalid)?;
            let picked = if let Some(point) = point {
                let reference = PointRef { entry: index, point };
                let h = c.handles.iter().find(|h| h.points.contains(&reference)).ok_or_else(invalid)?;
                Some((h.kind, reference))
            } else {
                None
            };
            s.clear_gesture();
            s.select(Some(index));
            s.picked = picked;
        }
        Action::Place { position } => {
            let c = s.active()?;
            let target = viewport::Target { id: c.id, world: vector(position)?.transform(&c.world), handle: None };
            s.place(p, view, &target)?;
        }
        action => s.change_entry(p, view, action)?,
    }
    s.redraw(p, view);
    s.page(p, view, instance)
}
