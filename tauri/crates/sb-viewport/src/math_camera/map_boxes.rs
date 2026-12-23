//! The boxes the camera frames for map objects that have no model. C#: `BoundingBoxHelper.GetDerivedBoundingBox`; for
//! everything else it is the framing box of the model.

use sb_io::{Matrix4x4, Vector3};
use sb_msb::Shape;

use super::BoundingBox;

/// The smallest half size of a region's box, so that a point region isn't framed at a few centimetres.
/// C#: `MinRegionHalfExtent`.
const MIN_REGION_HALF: f32 = 1.0;

/// The box of a region in the world: `drawn`, the box of its primitive, if that has a size. If not, it comes from the
/// shape, and `parent` is the world matrix of the map. A region without a shape, or with a composite one, then gets
/// `framing`, the framing box of its primitive.
pub fn region_box(
    drawn: BoundingBox,
    framing: BoundingBox,
    position: Vector3,
    shape: Option<&Shape>,
    parent: &Matrix4x4,
) -> BoundingBox {
    if has_size(drawn) {
        return at_least_minimum(drawn);
    }
    // Boxes and cylinders stand on the region's position
    let standing = |height: f32| position + Vector3::new(0.0, height / 2.0, 0.0);
    let local = match shape {
        Some(Shape::Box { width, depth, height }) => {
            BoundingBox::around(standing(*height), Vector3::new(width / 2.0, height / 2.0, depth / 2.0))
        }
        Some(Shape::Cylinder { radius, height }) => {
            BoundingBox::around(standing(*height), Vector3::new(*radius, height / 2.0, *radius))
        }
        Some(Shape::Sphere { radius }) => BoundingBox::around(position, Vector3::splat(*radius)),
        Some(Shape::Circle { radius }) => BoundingBox::around(position, Vector3::new(*radius, 0.5, *radius)),
        Some(Shape::Rectangle { width, depth }) => {
            BoundingBox::around(position, Vector3::new(width / 2.0, 0.5, depth / 2.0))
        }
        Some(Shape::Point {}) => BoundingBox::around(position, Vector3::ONE),
        Some(Shape::Composite { .. }) | None => framing,
    };
    at_least_minimum(local.transform(parent))
}

/// The box of a light in the world. `parent` is the world matrix of its map.
pub fn light_box(position: Vector3, radius: f32, parent: &Matrix4x4) -> BoundingBox {
    BoundingBox::around(position, Vector3::splat(radius)).transform(parent)
}

/// `IsUsable`
fn has_size(bounds: BoundingBox) -> bool {
    let size = bounds.size();
    [size.x, size.y, size.z].iter().all(|side| side.is_finite() && *side >= 0.0) && size.length_squared() > 0.0
}

/// `EnsureMinimumSize`
fn at_least_minimum(bounds: BoundingBox) -> BoundingBox {
    let half = (bounds.size() * 0.5).max(Vector3::splat(MIN_REGION_HALF));
    BoundingBox::around((bounds.min + bounds.max) * 0.5, half)
}
