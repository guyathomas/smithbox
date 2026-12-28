//! An incomplete chain has no document entry until there are two
//! distinct positions. Extending or joining creates one undo step.
use super::*;

#[derive(Clone, Copy)]
pub(crate) struct Target {
    pub local: Vector3,
    pub point: Option<PointRef>,
    pub view: Option<Vector3>,
}

fn facing(up: Vector3, view: Option<Vector3>) -> Vector3 {
    let level = |v: Vector3| v - up * v.dot(up);
    if let Some(direction) = view {
        let toward = level(-direction);
        if toward.length_squared().is_finite() && toward.length_squared() > 1e-6 {
            return toward.normalize();
        }
    }
    let z = level(Vector3::UNIT_Z);
    if z.length_squared() > 1e-6 {
        z.normalize()
    } else {
        level(Vector3::UNIT_X).normalize()
    }
}

impl Session {
    pub(super) fn place(&mut self, p: &mut Project, existing: Option<&Edge>, target: Target) -> Result<()> {
        let local = fields::vector(fields::xyz(target.local))?;
        let Stamp { view, id, .. } = self.stamp;
        let fresh;
        let edge = match existing {
            Some(file) => file,
            None => {
                fresh = actions::empty(model(p, view, id)?)?;
                &fresh
            }
        };
        let kind = match self.mode {
            Mode::Off | Mode::Select => return Err(AppError::invalid("Choose a tool to draw new EDGE entries")),
            Mode::AddGrapple => {
                let up = self.up(p)?;
                let direction = facing(up, target.view);
                let variation = edit::object_variation(EdgeType::Grapple);
                let (base, index) = edit::add_grapple(edge, local, direction, Some(variation)).ok_or_else(invalid)?;
                let next = edit::set_pull_point(&base, index, true, up);
                self.replace(p, next, "Add_Grapple", None)?;
                self.select(Some(index));
                self.picked = Some((HandleKind::Grapple, PointRef { entry: index, point: 1 }));
                return Ok(());
            }
            Mode::DrawHang => EdgeType::Hang,
            Mode::DrawHug => EdgeType::Hug,
        };
        let handles = edit::handles(edge);
        let endpoint = target.point.and_then(|point| {
            let h = edit::find(&handles, HandleKind::Vertex, point)?;
            (edge.edges.get(point.entry)?.r#type == kind && h.end().is_some()).then_some(h)
        });
        match self.draw {
            None => {
                if let Some(hit) = endpoint {
                    self.select(hit.entry());
                    self.draw = Some(Draw::End(hit.points[0]));
                } else {
                    self.draw = Some(Draw::First(local));
                }
            }
            Some(Draw::First(start)) => {
                if (start - local).length() < 1e-4 {
                    return Ok(());
                }
                let (next, index) = edit::add_chain(edge, kind, start, local, Some(edit::object_variation(kind)))
                    .ok_or_else(invalid)?;
                let label = model_core::text(p, &format!("MAP_EdgeEditor_Type_{kind:?}"), &[]);
                self.replace(p, next, "Add_Chain", Some(label))?;
                self.select(Some(index));
                self.draw = Some(Draw::End(PointRef { entry: index, point: 2 }));
            }
            Some(Draw::End(point)) => {
                let end = edit::find(&handles, HandleKind::Vertex, point).filter(|h| h.end().is_some());
                let Some(end) = end else {
                    self.draw = None;
                    self.message = Some(model_core::text(p, "MAP_EdgeEditor_Drawing_Lost", &[]));
                    return Ok(());
                };
                let from_tail = end.end() == Some(edit::ChainEnd::Tail);
                if let Some(other) = endpoint {
                    let (tail, head) = if from_tail { (end, other) } else { (other, end) };
                    if let Some((joined, index)) = edit::join(edge, tail, head) {
                        self.replace(p, joined, "Join", None)?;
                        self.select(Some(index));
                        return Ok(());
                    }
                }
                if let Some((extended, index)) = edit::extend(edge, end, local) {
                    self.replace(p, extended, "Extend", None)?;
                    self.select(Some(index));
                    self.draw = Some(Draw::End(PointRef { entry: index, point: if from_tail { 2 } else { 1 } }));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grapple_faces_the_camera_in_the_horizontal_plane() {
        assert_eq!(facing(Vector3::UNIT_Y, Some(Vector3::new(2., 5., 0.))), -Vector3::UNIT_X);
        assert_eq!(facing(Vector3::UNIT_Y, Some(-Vector3::UNIT_Y)), Vector3::UNIT_Z);
        assert_eq!(facing(Vector3::UNIT_Z, None), Vector3::UNIT_X);
    }
}
