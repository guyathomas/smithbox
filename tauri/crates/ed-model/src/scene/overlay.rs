//! A non-pickable layer of local model geometry. Changing the display
//! rotation moves the existing renderables without uploading new geometry.
use sb_contract::{AppError, Result};
use sb_io::{Matrix4x4, Vector3};
use sb_render::{
    debug_primitives::{Primitive, PrimitiveLook, PrimitiveProxy, Shape},
    scene_core::DrawOrder,
    viewport_host::Stage,
};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Layer {
    objects: Vec<PrimitiveProxy>,
    world: Option<Matrix4x4>,
}
impl Layer {
    pub fn turn(&mut self, world: Matrix4x4) {
        if self.world != Some(world) {
            self.world = Some(world);
            for proxy in &self.objects {
                proxy.change(|look| look.world = world)
            }
        }
    }
    pub fn push(&mut self, stage: &Stage, shape: Shape, color: [u8; 4], front: bool) -> Result<()> {
        let primitive = Primitive::new(&stage.card.resources, &shape).map_err(|e| AppError::internal(e.to_string()))?;
        let order = if color[3] < 255 { DrawOrder::Transparent } else { DrawOrder::Opaque };
        let look = PrimitiveLook {
            order,
            world: self.world.unwrap_or(Matrix4x4::IDENTITY),
            can_be_clicked: false,
            ..PrimitiveLook::new(color)
        };
        let destination = if front { &stage.overlay } else { &stage.scene };
        self.objects.push(PrimitiveProxy::new(destination, &primitive, look));
        Ok(())
    }
    pub fn faces(
        stage: &Stage,
        world: Matrix4x4,
        faces: impl IntoIterator<Item = ([Vector3; 3], [u8; 4])>,
    ) -> Result<Self> {
        let mut layer = Self { world: Some(world), objects: Vec::new() };
        let mut colors = BTreeMap::<_, Vec<_>>::new();
        for (face, color) in faces {
            colors.entry(color).or_default().push(face)
        }
        for (color, triangles) in colors {
            layer.push(stage, Shape::triangles(triangles), color, false)?
        }
        Ok(layer)
    }
    pub fn face(stage: &Stage, world: Matrix4x4, points: [Vector3; 3], color: [u8; 4]) -> Result<Self> {
        let mut layer = Self { world: Some(world), objects: Vec::new() };
        let [a, b, c] = points;
        layer.push(stage, Shape::triangles([points]), color, true)?;
        layer.push(stage, Shape::lines([[a, b], [b, c], [c, a]]), [color[0], color[1], color[2], 255], true)?;
        Ok(layer)
    }
}
