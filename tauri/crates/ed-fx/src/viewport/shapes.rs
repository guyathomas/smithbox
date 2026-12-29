//! Static FXR emitter wireframes use the selected tree state. Node actions
//! precede config actions, even when the simulation is currently in a different state.
use super::debug::{Layer, Lines};
use sb_fx::fxr3::{FxrAction, FxrActionView, FxrPropertyFunction as Function};
use sb_fxmodel::fx_model::{FxEffect, FxItemKind, ItemId};
use sb_fxmodel::fx_runtime::{config_index, state_config_map};
use sb_io::{Matrix4x4, Vector3};
use sb_viewport::BoundingBox;

type Action<'a> = FxrActionView<'a, &'a FxrAction>;
const X: Vector3 = Vector3::UNIT_X;
const Y: Vector3 = Vector3::UNIT_Y;
const Z: Vector3 = Vector3::UNIT_Z;
const O: Vector3 = Vector3::ZERO;

#[derive(Default)]
pub(super) struct Shapes {
    pub lines: Lines,
    pub nodes: usize,
    pub shapes: usize,
}

pub(super) fn owner(effect: &FxEffect, mut item: ItemId) -> Option<ItemId> {
    loop {
        let place = effect.place(item)?;
        if place.kind == FxItemKind::Node {
            return Some(item);
        }
        item = place.parent?;
    }
}

impl Shapes {
    pub fn build(effect: &FxEffect, selected: Option<ItemId>, state: usize, shapes: bool, axes: bool) -> Self {
        let mut result = Self::default();
        let FxEffect::Fxr(e) = effect else { return result };
        let mut stack = vec![(&e.fxr().root, e.node_ids(), Matrix4x4::IDENTITY)];
        while let Some((node, ids, parent)) = stack.pop() {
            result.nodes += 1;
            let config =
                config_index(state_config_map(node), node.configs.len(), state as i32).map(|i| &node.configs[i]);
            let actions = || {
                node.actions
                    .iter()
                    .chain(config.into_iter().flat_map(|c| &c.actions))
                    .map(|a| FxrActionView::new(e.schema(), a, e.game()))
                    .filter(FxrActionView::is_typed)
            };
            let mut local = Matrix4x4::IDENTITY;
            for action in actions() {
                if action.definition().and_then(|d| d.slot.as_deref()) == Some("NodeTransform") {
                    let degrees = vector(&action, "rotation");
                    local = Matrix4x4::from_rotation_z(degrees.z.to_radians())
                        * Matrix4x4::from_rotation_x(degrees.x.to_radians())
                        * Matrix4x4::from_rotation_y(degrees.y.to_radians())
                        * Matrix4x4::from_translation(vector(&action, "offset"));
                }
            }
            let world = local * parent;
            let chosen = Some(ids.id) == selected;
            if axes && node.r#type != 2000 {
                for (layer, axis) in [(Layer::AxisX, X), (Layer::AxisY, Y), (Layer::AxisZ, Z)] {
                    result.lines.add(layer, world.translation(), (axis * 0.15).transform(&world));
                }
            }
            if node.r#type == 2001 {
                result.lines.cross(if chosen { Layer::Selected } else { Layer::Proxies }, &world, 0.25);
            }
            if shapes && config.is_some() {
                for action in actions() {
                    let Some(def) = action.definition().filter(|d| d.slot.as_deref() == Some("EmitterShape")) else {
                        continue;
                    };
                    let layer = if chosen { Layer::Selected } else { Layer::Shapes };
                    if emitter(&mut result.lines, layer, &action, &def.name, &world) {
                        result.shapes += 1;
                    }
                }
            }
            stack.extend(node.children.iter().zip(&ids.children).rev().map(|(node, ids)| (node, ids, world)));
        }
        result
    }
}

fn vector(v: &Action, name: &str) -> Vector3 {
    match v.get_value(name).unwrap_or_default().as_slice() {
        &[x, y, z, ..] => Vector3::new(x as f32, y as f32, z as f32),
        _ => O,
    }
}

fn int(v: &Action, name: &str) -> i32 {
    v.get_value(name).ok().and_then(|x| x.first().copied()).unwrap_or_default() as i32
}

fn scalar(v: &Action, name: &str) -> f32 {
    let Ok(c) = v.get_curve(name) else { return 0. };
    match c.function {
        Function::Zero => return 0.,
        Function::One => return 1.,
        Function::Constant => c.constant.as_ref().and_then(|x| x.first()),
        Function::ComponentHermite => c.component_keyframes.as_ref().and_then(|x| x.first()?.first()?.value.first()),
        _ => c.keyframes.first().and_then(|x| x.value.first()),
    }
    .copied()
    .unwrap_or_default()
}

fn emitter(lines: &mut Lines, layer: Layer, v: &Action, name: &str, world: &Matrix4x4) -> bool {
    let radius = || scalar(v, "radius");
    let half = |axis| scalar(v, axis) * 0.5;
    match name {
        "PointEmitterShape" => lines.cross(layer, world, 0.1),
        "DiskEmitterShape" => lines.circle(layer, world, O, X, Y, radius()),
        "RectangleEmitterShape" => {
            let x = X * half("sizeX");
            let y = Y * half("sizeY");
            let corners = [-x - y, x - y, x + y, -x + y].map(|p| p.transform(world));
            for i in 0..4 {
                lines.add(layer, corners[i], corners[(i + 1) % 4]);
            }
        }
        "SphereEmitterShape" => {
            let radius = radius();
            for (a, b) in [(X, Y), (Y, Z), (X, Z)] {
                lines.circle(layer, world, O, a, b, radius);
            }
            return true;
        }
        "BoxEmitterShape" => {
            let h = Vector3::new(half("sizeX"), half("sizeY"), half("sizeZ"));
            lines.cube(layer, world, BoundingBox::new(-h, h));
        }
        "CylinderEmitterShape" => {
            let (axis, b) = if int(v, "yAxis") != 0 { (Y, Z) } else { (Z, Y) };
            let delta = axis * half("height");
            let r = radius();
            for end in [delta, -delta] {
                lines.circle(layer, world, end, X, b, r);
            }
            for side in [X, -X, b, -b] {
                lines.add(layer, (side * r + delta).transform(world), (side * r - delta).transform(world));
            }
        }
        _ => return false,
    }
    if v.names().any(|n| n == "direction") {
        arrow(lines, world, int(v, "direction"), name);
    }
    true
}

fn arrow(lines: &mut Lines, world: &Matrix4x4, mode: i32, name: &str) {
    let local = |axis: Vector3| axis.transform_normal(world).normalize();
    let dir = match mode {
        0 if matches!(name, "PointEmitterShape" | "DiskEmitterShape" | "RectangleEmitterShape") => local(Z),
        1 => Y,
        2 => -Y,
        3 => Z,
        4 => local(Y),
        5 => local(-Y),
        6 => local(Z),
        _ => return,
    };
    let start = world.translation();
    let end = start + dir * 0.5;
    let side = dir.cross(if dir.y.abs() > 0.9 { X } else { Y }).normalize() * 0.06;
    let back = end - dir * 0.12;
    lines.add(Layer::Directions, start, end);
    lines.add(Layer::Directions, end, back + side);
    lines.add(Layer::Directions, end, back - side);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direction_flags_distinguish_world_and_local_axes() {
        let mut lines = Lines::default();
        let world = Matrix4x4::from_rotation_x(std::f32::consts::FRAC_PI_2) * Matrix4x4::from_translation(X);
        arrow(&mut lines, &world, 0, "BoxEmitterShape");
        assert!(lines.layers.is_empty());
        arrow(&mut lines, &world, 1, "BoxEmitterShape");
        arrow(&mut lines, &world, 4, "PointEmitterShape");
        let tips = &lines.layers[&Layer::Directions];
        assert_eq!(tips.len(), 6);
        assert_eq!(tips[0], [X, X + Y * 0.5]);
        assert!(tips[3][1].distance(X + Z * 0.5) < 1e-6);
    }
}
