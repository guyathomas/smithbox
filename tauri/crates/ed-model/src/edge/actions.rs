use super::*;
use fields::{vector, xyz};

#[derive(Deserialize, TS)]
#[serde(tag = "kind")]
pub(crate) enum Action {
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

pub(crate) enum Command {
    Panel(Action),
    Place(Option<Target>),
    Pick(Option<(usize, Option<u8>)>),
    Move(Vector3),
    Finish,
}

pub(super) fn action(p: &mut Project, req: Request) -> Result<Page> {
    apply(p, req.stamp, Command::Panel(req.action))?.page(p)
}

pub(crate) fn apply(p: &mut Project, stamp: Stamp, command: Command) -> Result<Arc<Session>> {
    let Stamp { view, id, .. } = stamp;
    let mut session = current(p, view).filter(|s| s.stamp == stamp).ok_or_else(stale)?.as_ref().clone();
    let doc = model(p, view, id)?;
    let existing = doc.edge().map(|s| s.data.clone());
    let before = existing.as_deref();
    session.message = None;
    let action = match command {
        Command::Panel(action) => action,
        _ if session.mode == Mode::Off => return Err(stale()),
        Command::Pick(Some((index, point))) => Action::Select { index, point },
        Command::Pick(None) => {
            session.select(None);
            publish(p, session);
            return current(p, view).cloned().ok_or_else(stale);
        }
        Command::Move(position) => Action::Move { position: xyz(position) },
        Command::Finish => Action::Finish,
        Command::Place(target) => {
            if !editable(p, doc)? {
                return Err(stale());
            }
            if let Some(target) = target {
                session.place(p, before, target)?;
            } else {
                session.message = Some(model_core::text(p, "MODEL_EdgeEditor_No_Target", &[]));
            }
            publish(p, session);
            return current(p, view).cloned().ok_or_else(stale);
        }
    };
    match action {
        Action::Select { index, point } => {
            let file = before.ok_or_else(invalid)?;
            file.edges.get(index).ok_or_else(invalid)?;
            session.select(Some(index));
            if let Some(point) = point {
                let reference = PointRef { entry: index, point };
                let handles = edit::handles(file);
                let handle = handles.iter().find(|h| h.points.contains(&reference)).ok_or_else(invalid)?;
                session.picked = Some((handle.kind, reference));
            }
        }
        Action::Frame => {
            before.and_then(|file| file.edges.get(session.selected?)).ok_or_else(invalid)?;
            session.focus = Arc::new(AtomicBool::new(true));
        }
        Action::Finish => session.draw = None,
        _ if !editable(p, doc)? => return Err(AppError::refused("Only Sekiro object EDGE files can be changed")),
        Action::Mode { mode } => {
            session.mode = mode;
            session.picked = None;
            session.draw = None;
        }
        Action::Place { position } => {
            session.place(p, before, Target { local: vector(position)?, point: None, view: None })?;
        }
        Action::Create => {
            if before.is_some() {
                return Err(stale());
            }
            let next = empty(doc)?;
            session.select(None);
            session.replace(p, next, "Create_File", None)?;
        }
        other => session.change(p, before.ok_or_else(invalid)?, other)?,
    }
    publish(p, session);
    current(p, view).cloned().ok_or_else(stale)
}

pub(super) fn empty(doc: &ModelDoc) -> Result<Edge> {
    edit::create_file(&doc.name).ok_or_else(|| AppError::invalid("This object has no numeric ID"))
}

impl Session {
    pub(super) fn select(&mut self, index: Option<usize>) {
        self.selected = index;
        self.draw = None;
        self.picked = None;
        self.focus = Arc::default();
    }

    pub(super) fn up(&self, p: &Project) -> Result<Vector3> {
        let Stamp { view, id, .. } = self.stamp;
        let display = p.parts.get::<ModelViews>()?.get(view)?.display_rotation();
        let space = model(p, view, id)?.edge_space() * Matrix4x4::from_quaternion(display);
        let up = Vector3::UNIT_Y.transform_normal(&space.invert().ok_or_else(invalid)?);
        if !up.length_squared().is_finite() {
            return Err(invalid());
        }
        Ok(if up.length_squared() < 1e-12 { Vector3::UNIT_Y } else { up.normalize() })
    }

    pub(super) fn replace(&mut self, p: &mut Project, next: Edge, title: &str, detail: Option<String>) -> Result<()> {
        let Stamp { view, id, .. } = self.stamp;
        let doc = model(p, view, id)?;
        if doc.edge().is_some_and(|s| s.data.as_ref() == &next) {
            return Ok(());
        }
        let key = format!("MAP_History_Edge_{title}");
        let label = match detail {
            Some(detail) => model_core::text(p, &key, &[&detail, &doc.name]),
            None => model_core::text(p, &key, &[&doc.name]),
        };
        p.take_back()?;
        current(p, view).filter(|s| s.stamp == self.stamp).ok_or_else(stale)?;
        model_core::edit_sidecar(p, view, id, next, label)?;
        self.stamp.revision = p.documents().version(id).ok_or_else(stale)?;
        Ok(())
    }

    fn change(&mut self, p: &mut Project, before: &Edge, action: Action) -> Result<()> {
        let mut selected = self.selected;
        let mut picked = None;
        let (next, title, detail) = match action {
            Action::Fix { issue } => {
                let problem = *edit::check(before).get(issue).ok_or_else(stale)?;
                let fixed = edit::fix(before, &problem, self.up(p)?);
                selected = fixed.edges.len().checked_sub(1).map(|last| last.min(problem.entry));
                let key = format!("MAP_EdgeEditor_Issue_{:?}", problem.kind);
                let text = model_core::text(p, &key, &[&problem.entry.to_string(), &problem.detail]);
                (fixed, "Fix", Some(text))
            }
            Action::FixAll => {
                selected = None;
                let (fixed, count) = edit::fix_all(before, self.up(p)?);
                (fixed, "Fix_All", Some(count.to_string()))
            }
            other => {
                let index = selected.ok_or_else(invalid)?;
                let entry = *before.edges.get(index).ok_or_else(invalid)?;
                match other {
                    Action::Set { row } => {
                        let mut next = before.clone();
                        next.edges[index] = row.into_entry()?;
                        let field = fields::changed_name(p, &entry, &next.edges[index]);
                        (next, "Field", Some(field))
                    }
                    Action::Pull { enabled } if entry.r#type == EdgeType::Grapple => {
                        let name = if enabled { "Add_Pull" } else { "Remove_Pull" };
                        (edit::set_pull_point(before, index, enabled, self.up(p)?), name, Some(index.to_string()))
                    }
                    Action::Split { at } if at > 0. && at < 1. && edit::is_segment(&entry) => {
                        (edit::split(before, index, at), "Split", Some(index.to_string()))
                    }
                    Action::Duplicate => {
                        let mut next = before.clone();
                        next.edges.insert(index + 1, entry);
                        selected = Some(index + 1);
                        (next, "Duplicate", Some(index.to_string()))
                    }
                    Action::Delete => {
                        let mut next = before.clone();
                        next.edges.remove(index);
                        selected = next.edges.len().checked_sub(1).map(|last| last.min(index));
                        (next, "Delete", Some(index.to_string()))
                    }
                    Action::DeleteChain if edit::is_segment(&entry) => {
                        selected = None;
                        (edit::delete_chain(before, index), "Delete_Chain", Some(entry.unk30.to_string()))
                    }
                    Action::DeletePoint | Action::Move { .. } => {
                        let (kind, point) = self.picked.ok_or_else(invalid)?;
                        let handles = edit::handles(before);
                        let handle = edit::find(&handles, kind, point).ok_or_else(stale)?;
                        if let Action::Move { position } = other {
                            let next = edit::move_handle(before, handle, vector(position)?);
                            picked = Some((kind, point));
                            (next, "Move", None)
                        } else {
                            selected = None;
                            (edit::delete_point(before, handle), "Delete_Point", None)
                        }
                    }
                    _ => return Err(invalid()),
                }
            }
        };
        self.replace(p, next, title, detail)?;
        self.select(selected);
        self.picked = picked;
        Ok(())
    }
}
