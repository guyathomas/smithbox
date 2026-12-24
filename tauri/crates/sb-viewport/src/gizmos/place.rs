use std::collections::HashSet;
use std::hash::Hash;

use sb_io::{Quaternion, Vector3};
use sb_settings::{GizmosOrigin, GizmosSpace};

use super::GizmoChoice;
use crate::math_camera::Transform;

/// Where the handles are for the selected objects. Each has its place in the world without the scale of its parents, and the middle of
/// what is drawn for it, if there is anything. `None` when none is selected. C#: `SelectionGizmoTarget.GetSelectionTransform`.
///
/// Several objects have the handles in the middle between them, turned as the first.
pub fn selection_place(
    objects: impl IntoIterator<Item = (Transform, Option<Vector3>)>,
    choice: GizmoChoice,
) -> Option<Transform> {
    let origin = |(place, middle): (Transform, Option<Vector3>)| match middle {
        Some(middle) if choice.origin == GizmosOrigin::BoundingBox => {
            Transform::new(middle, place.rotation, place.scale)
        }
        _ => place,
    };
    let mut objects = objects.into_iter().map(origin);
    let mut place = objects.next()?;
    let (sum, count) = objects.fold((place.position, 1), |(sum, count), object| (sum + object.position, count + 1));
    if count > 1 {
        place = Transform::new(sum * (1.0 / count as f32), place.rotation, Vector3::ONE);
    }
    if choice.space == GizmosSpace::World {
        place.rotation = Quaternion::IDENTITY;
    }
    Some(place)
}

/// The objects that a drag moves itself. One whose parent is selected too, or a parent of that, already follows it, and would be moved
/// twice. C#: `GetMovedSelection`.
pub fn without_children<T: Copy + Eq + Hash>(selected: &[T], parent: impl Fn(T) -> Option<T>) -> Vec<T> {
    let all: HashSet<T> = selected.iter().copied().collect();
    let follows =
        |object: &T| std::iter::successors(parent(*object), |object| parent(*object)).any(|up| all.contains(&up));
    selected.iter().copied().filter(|object| !follows(object)).collect()
}
