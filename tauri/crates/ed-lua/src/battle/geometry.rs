//! LuaViewer measures distances on the ground. A target without a mesh is
//! a fixed point in the viewer, also when the character has moved.
use crate::sim::LuaScene;
use sb_io::{Matrix4x4, Vector3};
use std::f32::consts::{PI, TAU};

pub(super) fn flat(v: Vector3) -> Vector3 {
    Vector3::new(v.x, 0.0, v.z)
}

pub(super) fn direction(v: Vector3, fallback: Vector3) -> Vector3 {
    let v = flat(v);
    if v.length_squared() > 1e-6 {
        v.normalize()
    } else {
        fallback
    }
}

pub(super) fn yaw(v: Vector3) -> f32 {
    v.x.atan2(v.z)
}

pub(super) fn angle(from: Vector3, front: Vector3, point: Vector3, limit: f32) -> f32 {
    let d = flat(point - from);
    if d.length_squared() < limit {
        return 0.0;
    }
    let mut angle = yaw(d) - yaw(front);
    if angle > PI {
        angle -= TAU;
    } else if angle < -PI {
        angle += TAU;
    }
    angle * 180.0 / PI
}

pub(super) fn facing(mut feet: Vector3, direction: Vector3, local_forward: Vector3) -> Matrix4x4 {
    feet.y = 0.0;
    Matrix4x4::from_rotation_y(yaw(direction) - yaw(local_forward)) * Matrix4x4::from_translation(feet)
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Pose {
    pub feet: Vector3,
    pub front: Vector3,
    pub local: Vector3,
}

impl Default for Pose {
    fn default() -> Self {
        Self { feet: Vector3::ZERO, front: Vector3::UNIT_Z, local: Vector3::UNIT_Z }
    }
}

impl Pose {
    pub fn of(world: Matrix4x4, local: Vector3) -> Self {
        let front = direction(local.transform_normal(&world), Vector3::UNIT_Z);
        Self { feet: world.translation(), front, local }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Placement {
    pub distance: f32,
    pub bearing: f32,
    pub walking_front: Option<Vector3>,
}

impl Default for Placement {
    fn default() -> Self {
        Self { distance: 5.0, bearing: 0.0, walking_front: None }
    }
}

impl Placement {
    fn direction(self, character: Pose) -> Vector3 {
        character.local.transform_normal(&Matrix4x4::from_rotation_y(self.bearing * PI / 180.0))
    }

    pub fn place(self, character: Pose, target_local: Vector3) -> Matrix4x4 {
        let dir = self.direction(character);
        facing(dir * self.distance, -dir, target_local)
    }

    /// MoveTargetTo: dragging the handle puts the target on the ground,
    /// facing the character, and updates the two controls together.
    pub fn drag(&mut self, character: Pose, target_local: Vector3, feet: Vector3) -> Matrix4x4 {
        let offset = feet - character.feet;
        self.distance = flat(offset).length();
        self.bearing = angle(character.feet, character.front, feet, 0.0);
        facing(feet, direction(-offset, -Vector3::UNIT_Z), target_local)
    }

    /// SetTargetPose: in first person the player chooses their own heading.
    /// If there is no target model, keep that heading for the AI's checks.
    pub fn walk(
        &mut self,
        character: Pose,
        target_local: Option<Vector3>,
        feet: Vector3,
        front: Vector3,
    ) -> Option<Matrix4x4> {
        self.walking_front = Some(front);
        if let Some(local) = target_local {
            self.distance = flat(feet - character.feet).length();
            self.bearing = angle(character.feet, character.front, feet, 1e-8);
            let mut world = facing(feet, front, local);
            world.m42 = feet.y;
            Some(world)
        } else {
            self.distance = flat(feet).length();
            self.bearing = angle(Vector3::ZERO, character.local, feet, 1e-8);
            None
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Scene {
    pub character: Option<Pose>,
    pub target: Option<Pose>,
    pub placement: Placement,
}

impl Scene {
    pub fn point(self) -> Vector3 {
        self.target
            .map(|t| t.feet)
            .unwrap_or_else(|| self.placement.direction(self.character.unwrap_or_default()) * self.placement.distance)
    }
}

impl LuaScene for Scene {
    fn distance(&self) -> f64 {
        match (self.character, self.target) {
            (Some(a), Some(b)) => flat(a.feet - b.feet).length() as f64,
            _ => self.placement.distance as f64,
        }
    }

    fn target_angle_from_self(&self) -> f64 {
        self.character.map_or(self.placement.bearing, |a| angle(a.feet, a.front, self.point(), 1e-8)) as f64
    }

    fn self_angle_from_target(&self) -> f64 {
        let to = self.character.unwrap_or_default().feet;
        if let Some(b) = self.target {
            angle(b.feet, b.front, to, 1e-8) as f64
        } else if let Some(front) = self.placement.walking_front {
            angle(self.point(), front, to, 1e-8) as f64
        } else {
            0.0
        }
    }
}
