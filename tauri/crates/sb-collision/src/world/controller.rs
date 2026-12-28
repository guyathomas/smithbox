//! Fixed-step first-person movement with buffered jumps, stepping up onto ledges and contact-plane sliding.

use super::{
    capsule::{is_ground, Contact},
    finite, is_slide, Capsule, CollisionSet, Hit, NO_MATERIAL,
};
use sb_io::Vector3;

pub const STEP_TIME: f32 = 1. / 60.;
pub const MAX_STEPS_PER_FRAME: usize = 5;
pub const ALLOWANCE: f32 = 0.02;
pub const NOCLIP_SPEED_FACTOR: f32 = 2.5;
pub const NOCLIP_EXIT_REACH: f32 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveSettings {
    pub walk_speed: f32,
    pub run_speed: f32,
    pub gravity: f32,
    pub jump_height: f32,
    pub step_height: f32,
    pub max_slope_cos: f32,
    pub ground_acceleration: f32,
    pub air_acceleration: f32,
    pub max_fall_speed: f32,
    pub coyote_time: f32,
    pub slide_not_standable: bool,
    pub jump_buffer: f32,
}

impl Default for MoveSettings {
    fn default() -> Self {
        Self {
            walk_speed: 4.,
            run_speed: 7.,
            gravity: 20.,
            jump_height: 1.,
            step_height: 0.45,
            max_slope_cos: (50. * std::f32::consts::PI / 180.).cos(),
            ground_acceleration: 40.,
            air_acceleration: 8.,
            max_fall_speed: 50.,
            coyote_time: 0.1,
            jump_buffer: 0.1,
            slide_not_standable: true,
        }
    }
}

impl MoveSettings {
    pub fn can_stand_on(&self, hit: &Hit) -> bool {
        hit.normal.y >= self.max_slope_cos && !(self.slide_not_standable && is_slide(hit.material))
    }

    /// Prevent overflows in gravity integration and impractically large slide and probe loops.
    fn valid(&self, capsule: Capsule) -> bool {
        let jump_speed = (2. * self.gravity * self.jump_height.max(0.)).sqrt();
        let max_motion = self.run_speed.max(self.walk_speed).max(self.max_fall_speed).max(jump_speed) * STEP_TIME;
        [
            self.walk_speed,
            self.run_speed,
            self.gravity,
            self.jump_height,
            self.step_height,
            self.max_slope_cos,
            self.ground_acceleration,
            self.air_acceleration,
            self.max_fall_speed,
            self.coyote_time,
            self.jump_buffer,
            capsule.radius,
            capsule.height,
            jump_speed,
        ]
        .into_iter()
        .all(f32::is_finite)
            && capsule.radius >= 0.01
            && capsule.height >= capsule.radius * 2.
            && self.step_height <= 1024.
            && max_motion.max(self.step_height) / (capsule.radius * 0.5) < 65536.
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Input {
    pub movement: Vector3,
    pub run: bool,
    pub jump: bool,
    pub fly: Vector3,
    pub rise: bool,
}

#[derive(Debug, Clone)]
pub struct Controller {
    pub capsule: Capsule,
    pub settings: MoveSettings,
    pub feet: Vector3,
    pub previous_feet: Vector3,
    pub velocity: Vector3,
    pub grounded: bool,
    pub ground_normal: Vector3,
    pub ground_material: u32,
    pub kill_height: f32,
    pub fell_out: bool,
    pub noclip: bool,
    pub step_count: usize,
    pub step_ups: usize,
    accumulator: f32,
    since_grounded: f32,
    jump_queued: f32,
    nearby: CollisionSet,
}

impl Controller {
    pub fn new(capsule: Capsule, settings: MoveSettings) -> Self {
        Self {
            capsule,
            settings,
            feet: Vector3::ZERO,
            previous_feet: Vector3::ZERO,
            velocity: Vector3::ZERO,
            grounded: false,
            ground_normal: Vector3::UNIT_Y,
            ground_material: NO_MATERIAL,
            kill_height: f32::MIN,
            fell_out: false,
            noclip: false,
            step_count: 0,
            step_ups: 0,
            accumulator: 0.,
            since_grounded: 0.,
            jump_queued: 0.,
            nearby: CollisionSet::default(),
        }
    }

    pub fn reset(&mut self, feet: Vector3) {
        if !finite(feet) {
            return;
        }
        self.feet = feet;
        self.previous_feet = feet;
        self.velocity = Vector3::ZERO;
        self.grounded = false;
        self.ground_normal = Vector3::UNIT_Y;
        self.accumulator = 0.;
        self.since_grounded = 0.;
        self.jump_queued = 0.;
        self.fell_out = false;
    }

    /// Keep flying if the nearest way out of solid collision would be too far.
    pub fn set_noclip(&mut self, world: &CollisionSet, on: bool) -> bool {
        if self.noclip == on {
            return true;
        }
        if on {
            self.noclip = true;
            self.grounded = false;
            self.velocity = Vector3::ZERO;
            return true;
        }
        let reach = Vector3::splat(NOCLIP_EXIT_REACH + self.capsule.height);
        world.copy_nearby(self.feet - reach, self.feet + reach, &mut self.nearby);
        let mut feet = self.feet;
        if !self.capsule.depenetrate(&self.nearby, &mut feet, ALLOWANCE, 16)
            || feet.distance(self.feet) > NOCLIP_EXIT_REACH
        {
            return false;
        }
        self.noclip = false;
        self.feet = feet;
        self.previous_feet = feet;
        self.velocity = Vector3::ZERO;
        self.grounded = false;
        self.since_grounded = self.settings.coyote_time + 1.;
        true
    }

    /// Aim at the ground or a wall. For a wall, try the ground just in front of it.
    pub fn find_standing_spot(
        world: &CollisionSet,
        capsule: Capsule,
        settings: MoveSettings,
        eye: Vector3,
        direction: Vector3,
        max_distance: f32,
    ) -> Option<(Vector3, Hit)> {
        let target = world.ray_cast(eye, direction, max_distance)?;
        let point = if settings.can_stand_on(&target) {
            target.point
        } else {
            let back = target.point + target.normal * (capsule.radius + 0.1);
            let ground = world.ray_cast(back + Vector3::new(0., 0.25, 0.), -Vector3::UNIT_Y, 200.)?;
            if !settings.can_stand_on(&ground) {
                return None;
            }
            ground.point
        };
        let start = point + Vector3::new(0., 0.01, 0.);
        let mut feet = start;
        if !capsule.depenetrate(world, &mut feet, ALLOWANCE, 8) || start.distance(feet) > capsule.radius {
            return None;
        }
        Some((feet, target))
    }

    pub fn teleport(&mut self, feet: Vector3) {
        self.reset(feet)
    }
    pub fn interpolated_feet(&self) -> Vector3 {
        self.previous_feet.lerp(self.feet, (self.accumulator / STEP_TIME).clamp(0., 1.))
    }

    pub fn update(&mut self, set: &CollisionSet, mut input: Input, frame_time: f32) {
        if !frame_time.is_finite()
            || !finite(input.movement)
            || !finite(input.fly)
            || !self.settings.valid(self.capsule)
        {
            return;
        }
        if input.jump {
            self.jump_queued = self.settings.jump_buffer
        }
        self.accumulator += frame_time.clamp(0., 0.25);
        let mut count = 0;
        while self.accumulator >= STEP_TIME && count < MAX_STEPS_PER_FRAME {
            self.step(set, input);
            self.accumulator -= STEP_TIME;
            count += 1;
            input.jump = false;
        }
        if count == MAX_STEPS_PER_FRAME && self.accumulator >= STEP_TIME {
            self.accumulator = 0.
        }
    }

    pub fn step(&mut self, world: &CollisionSet, input: Input) {
        const DT: f32 = STEP_TIME;
        let s = self.settings;
        if !finite(input.movement) || !finite(input.fly) || !s.valid(self.capsule) {
            return;
        }
        let gather = s.run_speed.max(s.max_fall_speed) * DT + s.step_height + self.capsule.radius + 0.5;
        world.copy_nearby(
            self.feet - Vector3::splat(gather),
            self.feet + Vector3::new(gather, self.capsule.height + gather, gather),
            &mut self.nearby,
        );
        self.previous_feet = self.feet;
        self.step_count += 1;
        let speed = if input.run { s.run_speed } else { s.walk_speed };
        if self.noclip {
            let fly = input.fly + if input.rise { Vector3::UNIT_Y } else { Vector3::ZERO };
            self.velocity = limit(fly) * speed * NOCLIP_SPEED_FACTOR;
            self.feet += self.velocity * DT;
            self.grounded = false;
            self.jump_queued = 0.;
            return;
        }
        if input.jump {
            self.jump_queued = self.jump_queued.max(s.jump_buffer)
        }
        let movement = limit(flat(input.movement));
        let desired = movement * speed;
        let mut horizontal = flat(self.velocity);
        if self.grounded {
            horizontal = move_towards(horizontal, desired, s.ground_acceleration * DT)
        } else if movement.length_squared() > 1e-6 {
            horizontal = move_towards(horizontal, desired, s.air_acceleration * DT)
        }
        self.since_grounded = if self.grounded { 0. } else { self.since_grounded + DT };
        self.jump_queued -= DT;

        let mut vertical = self.velocity.y;
        let jumped = self.jump_queued > 0. && self.since_grounded <= s.coyote_time && vertical <= 0.01;
        if jumped {
            vertical = (2. * s.gravity * s.jump_height.max(0.)).sqrt();
            self.jump_queued = 0.;
            self.since_grounded = s.coyote_time + 1.;
            self.grounded = false;
        } else if self.grounded {
            vertical = 0.
        } else {
            vertical = (vertical - s.gravity * DT).max(-s.max_fall_speed)
        }
        let mut velocity = Vector3 { y: vertical, ..horizontal };
        let on_ground = self.grounded && !jumped;
        let mut feet = self.feet;
        let across = flat(velocity) * DT;
        if across.length_squared() > 1e-10 {
            let start = feet;
            self.slide(&mut feet, across, on_ground, &mut velocity);
            if on_ground && flat(feet - start).length() < flat(across).length() * 0.7 {
                if let Some(stepped) = self.try_step_up(start, across) {
                    if flat(stepped - start).length() > flat(feet - start).length() + 0.005 {
                        feet = stepped;
                        self.step_ups += 1;
                    }
                }
            }
        }
        let landed = velocity.y.abs() > 1e-6
            && self.slide(&mut feet, Vector3::new(0., velocity.y * DT, 0.), false, &mut velocity)
            && velocity.y <= 0.;
        self.grounded = false;
        if !jumped && velocity.y <= 0.01 {
            let reach = if on_ground { s.step_height } else { 0.05 };
            if let Some(hit) = self.probe_ground(&mut feet, reach) {
                self.grounded = true;
                self.ground_normal = hit.normal;
                self.ground_material = hit.material;
                velocity.y = 0.;
            }
        }
        if !self.grounded {
            self.ground_material = NO_MATERIAL
        }
        if landed && !self.grounded {
            velocity.y = velocity.y.min(0.)
        }
        self.capsule.depenetrate(&self.nearby, &mut feet, ALLOWANCE, 8);
        self.feet = feet;
        self.velocity = velocity;
        if feet.y < self.kill_height {
            self.fell_out = true
        }
    }

    /// Use displacements shorter than half a radius so thin walls still register at running speed.
    fn slide(&self, feet: &mut Vector3, displacement: Vector3, flatten: bool, velocity: &mut Vector3) -> bool {
        let mut grounded = false;
        let n = ((displacement.length() / (self.capsule.radius * 0.5)).ceil() as usize).clamp(1, 65536);
        let mut step = displacement / n as f32;
        for _ in 0..n {
            *feet += step;
            for _ in 0..4 {
                let Some(hit) = self.capsule.deepest(&self.nearby, *feet, ALLOWANCE, None) else { break };
                let mut normal = hit.normal;
                let mut amount = hit.depth - ALLOWANCE * 0.5;
                let mut walkable = is_ground(normal, hit.face, self.settings.max_slope_cos)
                    && !(self.settings.slide_not_standable && is_slide(hit.material));
                if walkable && flatten && hit.point.y - feet.y > self.settings.step_height + 0.01 {
                    walkable = false
                }
                if flatten && !walkable {
                    let side = flat(normal);
                    let length = side.length();
                    if length > 1e-3 {
                        amount /= length.max(0.2);
                        normal = side / length;
                    }
                }
                if walkable && flatten {
                    feet.y += amount / normal.y.max(0.2)
                } else {
                    *feet += normal * amount
                }
                if walkable {
                    grounded = true;
                    if velocity.y < 0. {
                        velocity.y = 0.
                    }
                    if step.y < 0. {
                        step.y = 0.
                    }
                } else {
                    *velocity -= normal * velocity.dot(normal).min(0.);
                    step -= normal * step.dot(normal).min(0.);
                }
            }
        }
        grounded
    }

    fn probe_ground(&self, feet: &mut Vector3, reach: f32) -> Option<Contact> {
        let mut drop = 0.03;
        while drop <= reach + 0.03 + 1e-4 {
            let test = *feet - Vector3::new(0., drop, 0.);
            if self.capsule.deepest(&self.nearby, test, ALLOWANCE, None).is_some() {
                let ground = (self.settings.max_slope_cos, self.settings.slide_not_standable);
                let hit = self.capsule.deepest(&self.nearby, test, ALLOWANCE, Some(ground))?;
                let lift = (hit.depth - ALLOWANCE * 0.5) / hit.normal.y.max(0.2);
                *feet = test + Vector3::new(0., lift, 0.);
                return Some(hit);
            }
            if drop + 0.05 <= drop {
                break;
            }
            drop += 0.05;
        }
        None
    }

    fn try_step_up(&self, start: Vector3, across: Vector3) -> Option<Vector3> {
        let mut feet = start;
        let mut scratch = Vector3::ZERO;
        self.slide(&mut feet, Vector3::new(0., self.settings.step_height, 0.), false, &mut scratch);
        let raised = feet.y - start.y;
        if raised < self.settings.step_height * 0.5 {
            return None;
        }
        scratch = Vector3::ZERO;
        self.slide(&mut feet, across, true, &mut scratch);
        let hit = self.probe_ground(&mut feet, raised + 0.05)?;
        if feet.y < start.y + 0.02 || hit.point.y - start.y > self.settings.step_height + 0.01 {
            return None;
        }
        (!self.capsule.overlaps(&self.nearby, feet, ALLOWANCE * 2.5)).then_some(feet)
    }
}

fn flat(v: Vector3) -> Vector3 {
    Vector3 { y: 0., ..v }
}
fn limit(v: Vector3) -> Vector3 {
    if v.length_squared() > 1. {
        v.normalize()
    } else {
        v
    }
}
fn move_towards(from: Vector3, to: Vector3, max_delta: f32) -> Vector3 {
    let delta = to - from;
    let length = delta.length();
    if length <= max_delta || length < 1e-6 {
        to
    } else {
        from + delta / length * max_delta
    }
}
