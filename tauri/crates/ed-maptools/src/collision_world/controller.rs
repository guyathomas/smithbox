use std::f32::consts::PI;

use sb_io::Vector3;

use super::capsule::{Capsule, Contacts};
use super::reader::is_slide;
use super::set::{CollisionSet, Hit};

/// How a player moves (`FirstPersonMoveSettings`). Speeds are in metres each second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveSettings {
    pub walk_speed: f32,
    pub run_speed: f32,
    pub gravity: f32,
    pub jump_height: f32,
    pub step_height: f32,
    /// The cosine of the steepest slope that can be stood on.
    pub max_slope: f32,
    pub ground_acceleration: f32,
    pub air_acceleration: f32,
    pub max_fall_speed: f32,
    /// How long after leaving the ground a jump still works, in seconds.
    pub coyote_time: f32,
    /// How long before landing a jump can be asked for.
    pub jump_buffer: f32,
    /// Materials that the game slides on can't be stood on.
    pub slides_are_steep: bool,
}

impl Default for MoveSettings {
    fn default() -> Self {
        Self {
            walk_speed: 4.0,
            run_speed: 7.0,
            gravity: 20.0,
            jump_height: 1.0,
            step_height: 0.45,
            max_slope: (50.0 * PI / 180.0).cos(),
            ground_acceleration: 40.0,
            air_acceleration: 8.0,
            max_fall_speed: 50.0,
            coyote_time: 0.1,
            jump_buffer: 0.1,
            slides_are_steep: true,
        }
    }
}

impl MoveSettings {
    pub fn can_stand_on(&self, hit: &Hit) -> bool {
        hit.normal.y >= self.max_slope && !(self.slides_are_steep && is_slide(hit.material))
    }
}

/// What the player asks for (`FirstPersonInput`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Input {
    /// Along the ground, at most 1 long.
    pub walk: Vector3,
    pub run: bool,
    pub jump: bool,
    /// Where the camera flies without collision.
    pub fly: Vector3,
    pub rise: bool,
}

/// Something that walks on collision like a player: it slides along walls, climbs steps, jumps and falls
/// (`FirstPersonController`). It moves in steps of 1/60 second, whatever the frame rate.
#[derive(Debug, Clone)]
pub struct Controller {
    pub capsule: Capsule,
    pub settings: MoveSettings,
    /// Below this it has fallen out of the map.
    pub kill_height: f32,
    feet: Vector3,
    previous_feet: Vector3,
    velocity: Vector3,
    ground: Option<Ground>,
    has_fallen_out: bool,
    is_flying: bool,
    time: f32,
    since_ground: f32,
    jump_queued: f32,
    steps_up: usize,
}

/// What a player stands on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ground {
    pub normal: Vector3,
    pub material: u32,
}

/// Where a player can be put.
#[derive(Debug, Clone)]
pub struct StandingSpot {
    /// What was aimed at.
    pub target: Hit,
    /// `None` when nobody can stand there.
    pub feet: Option<Vector3>,
}

pub const STEP_TIME: f32 = 1.0 / 60.0;
const MAX_STEPS: usize = 5;
/// How deep it may be in collision, so that it keeps touching the ground.
const ALLOWANCE: f32 = 0.02;
const FLYING_FACTOR: f32 = 2.5;
/// How far it is moved at most to get out of a wall that it flew into.
const FLYING_EXIT: f32 = 1.5;

/// A place on the ground below.
struct Probe {
    feet: Vector3,
    ground: Ground,
    point: Vector3,
}

/// A move that is stopped and turned by what it meets.
struct Slide {
    feet: Vector3,
    velocity: Vector3,
    has_touched_ground: bool,
}

impl Controller {
    pub fn new(capsule: Capsule, settings: MoveSettings) -> Self {
        Self {
            capsule,
            settings,
            kill_height: f32::MIN,
            feet: Vector3::ZERO,
            previous_feet: Vector3::ZERO,
            velocity: Vector3::ZERO,
            ground: None,
            has_fallen_out: false,
            is_flying: false,
            time: 0.0,
            since_ground: 0.0,
            jump_queued: 0.0,
            steps_up: 0,
        }
    }

    pub fn feet(&self) -> Vector3 {
        self.feet
    }

    /// Between the last two steps, for a picture at this moment.
    pub fn shown_feet(&self) -> Vector3 {
        self.previous_feet.lerp(self.feet, (self.time / STEP_TIME).clamp(0.0, 1.0))
    }

    pub fn velocity(&self) -> Vector3 {
        self.velocity
    }

    /// `None` in the air.
    pub fn ground(&self) -> Option<Ground> {
        self.ground
    }

    pub fn has_fallen_out(&self) -> bool {
        self.has_fallen_out
    }

    pub fn is_flying(&self) -> bool {
        self.is_flying
    }

    /// How many steps of stairs were climbed.
    pub fn steps_up(&self) -> usize {
        self.steps_up
    }

    /// Puts it somewhere, without speed. It goes on flying if it did.
    pub fn place(&mut self, feet: Vector3) {
        self.feet = feet;
        self.previous_feet = feet;
        self.velocity = Vector3::ZERO;
        self.ground = None;
        self.time = 0.0;
        self.since_ground = 0.0;
        self.jump_queued = 0.0;
        self.has_fallen_out = false;
    }

    /// Goes through collision or stops doing that. False when it is too far inside something to stop there.
    pub fn set_flying(&mut self, world: &CollisionSet, is_flying: bool) -> bool {
        if is_flying == self.is_flying {
            return true;
        }
        if !is_flying {
            let reach = Vector3::splat(FLYING_EXIT + self.capsule.height());
            let near = world.near((self.feet - reach, self.feet + reach));
            let (feet, is_free) = self.capsule.depenetrate(&near, self.feet, ALLOWANCE, 16);
            if !is_free || feet.distance(self.feet) > FLYING_EXIT {
                return false;
            }
            self.feet = feet;
            self.previous_feet = feet;
            // It can't jump before it has landed
            self.since_ground = self.settings.coyote_time + 1.0;
        }
        self.is_flying = is_flying;
        self.ground = None;
        self.velocity = Vector3::ZERO;
        true
    }

    /// Moves it for the time of a frame.
    pub fn update(&mut self, world: &CollisionSet, mut input: Input, frame_time: f32) {
        if input.jump {
            self.jump_queued = self.settings.jump_buffer;
        }
        self.time += frame_time.clamp(0.0, 0.25);
        let mut steps = 0;
        while self.time >= STEP_TIME && steps < MAX_STEPS {
            self.step(world, input);
            self.time -= STEP_TIME;
            steps += 1;
            // The other steps of this frame don't press it again
            input.jump = false;
        }
        if steps == MAX_STEPS && self.time >= STEP_TIME {
            self.time = 0.0;
        }
    }

    /// Moves it for [`STEP_TIME`].
    pub fn step(&mut self, world: &CollisionSet, input: Input) {
        let settings = self.settings;
        self.previous_feet = self.feet;
        if self.is_flying {
            let up = if input.rise { Vector3::UNIT_Y } else { Vector3::ZERO };
            let speed = if input.run { settings.run_speed } else { settings.walk_speed };
            self.velocity = at_most_one(input.fly + up) * speed * FLYING_FACTOR;
            self.feet += self.velocity * STEP_TIME;
            self.ground = None;
            self.jump_queued = 0.0;
            return;
        }

        // Everything that a step can reach
        let reach = settings.run_speed.max(settings.max_fall_speed) * STEP_TIME
            + settings.step_height
            + self.capsule.radius()
            + 0.5;
        let up = Vector3::new(reach, self.capsule.height() + reach, reach);
        let set = &world.near((self.feet - Vector3::splat(reach), self.feet + up));

        let (velocity, has_jumped) = self.next_velocity(input);
        let on_ground = self.ground.is_some() && !has_jumped;
        let across = Vector3::new(velocity.x, 0.0, velocity.z) * STEP_TIME;
        let mut slide = Slide { feet: self.feet, velocity, has_touched_ground: false };
        if across.length_squared() > 1e-10 {
            let start = slide.feet;
            self.slide(set, &mut slide, across, on_ground);
            let moved = horizontal(slide.feet - start);
            if on_ground && moved < horizontal(across) * 0.7 {
                let stepped = self.step_up(set, start, across);
                if let Some(stepped) = stepped.filter(|stepped| horizontal(*stepped - start) > moved + 0.005) {
                    slide.feet = stepped;
                    self.steps_up += 1;
                }
            }
        }
        let mut has_landed = false;
        if slide.velocity.y.abs() > 1e-6 {
            slide.has_touched_ground = false;
            let fall = Vector3::new(0.0, slide.velocity.y * STEP_TIME, 0.0);
            self.slide(set, &mut slide, fall, false);
            has_landed = slide.has_touched_ground && slide.velocity.y <= 0.0;
        }
        let Slide { mut feet, mut velocity, .. } = slide;

        // The ground is followed down slopes and stairs, and found again after a fall
        self.ground = None;
        if !has_jumped && velocity.y <= 0.01 {
            let reach = if on_ground { settings.step_height } else { 0.05 };
            if let Some(probe) = self.probe(set, feet, reach) {
                feet = probe.feet;
                self.ground = Some(probe.ground);
                velocity.y = 0.0;
            }
        }
        if has_landed && self.ground.is_none() {
            velocity.y = velocity.y.min(0.0);
        }
        // What is left where two pushes disagree
        self.feet = self.capsule.depenetrate(set, feet, ALLOWANCE, 8).0;
        self.velocity = velocity;
        if self.feet.y < self.kill_height {
            self.has_fallen_out = true;
        }
    }

    /// Walking, jumping and falling. Tells whether it jumps now.
    fn next_velocity(&mut self, input: Input) -> (Vector3, bool) {
        let settings = &self.settings;
        if input.jump {
            self.jump_queued = self.jump_queued.max(settings.jump_buffer);
        }
        let walk = at_most_one(Vector3::new(input.walk.x, 0.0, input.walk.z));
        let wanted = walk * if input.run { settings.run_speed } else { settings.walk_speed };
        let mut velocity = Vector3::new(self.velocity.x, 0.0, self.velocity.z);
        // In the air it keeps its speed while nothing is asked
        if self.ground.is_some() {
            velocity = towards(velocity, wanted, settings.ground_acceleration * STEP_TIME);
        } else if walk.length_squared() > 1e-6 {
            velocity = towards(velocity, wanted, settings.air_acceleration * STEP_TIME);
        }

        self.since_ground = if self.ground.is_some() { 0.0 } else { self.since_ground + STEP_TIME };
        self.jump_queued -= STEP_TIME;
        if self.jump_queued > 0.0 && self.since_ground <= settings.coyote_time && self.velocity.y <= 0.01 {
            velocity.y = (2.0 * settings.gravity * settings.jump_height.max(0.0)).sqrt();
            self.jump_queued = 0.0;
            self.since_ground = settings.coyote_time + 1.0;
            return (velocity, true);
        }
        if self.ground.is_none() {
            velocity.y = (self.velocity.y - settings.gravity * STEP_TIME).max(-settings.max_fall_speed);
        }
        (velocity, false)
    }

    /// Moves by `distance` in small parts, and out of what it gets into. `is_walking` keeps it from being lifted by walls.
    fn slide(&self, set: &CollisionSet, slide: &mut Slide, distance: Vector3, is_walking: bool) {
        let settings = &self.settings;
        let count = ((distance.length() / (self.capsule.radius() * 0.5)).ceil() as usize).max(1);
        let mut part = distance / count as f32;
        for _ in 0..count {
            slide.feet += part;
            for _ in 0..4 {
                let Some(contact) = self.capsule.deepest(set, slide.feet, ALLOWANCE, Contacts::All) else { break };
                let mut amount = contact.depth - ALLOWANCE * 0.5;
                let mut normal = contact.normal;
                let is_slide = settings.slides_are_steep && is_slide(contact.material);
                // An edge that is higher than a step is a wall
                let is_high = is_walking && contact.point.y - slide.feet.y > settings.step_height + 0.01;
                if contact.is_ground(settings.max_slope) && !is_slide && !is_high {
                    // Straight up while walking, so that slopes and seams don't slow it down
                    if is_walking {
                        slide.feet.y += amount / normal.y.max(0.2);
                    } else {
                        slide.feet += normal * amount;
                    }
                    slide.has_touched_ground = true;
                    slide.velocity.y = slide.velocity.y.max(0.0);
                    part.y = part.y.max(0.0);
                    continue;
                }
                if is_walking {
                    let side = Vector3::new(normal.x, 0.0, normal.z);
                    let length = side.length();
                    if length > 1e-3 {
                        normal = side / length;
                        amount /= length.max(0.2);
                    }
                }
                slide.feet += normal * amount;
                slide.velocity -= slide.velocity.dot(normal).min(0.0) * normal;
                part -= part.dot(normal).min(0.0) * normal;
            }
        }
    }

    /// The ground that is at most `reach` below. What is met on the way down ends the search, as the ground isn't
    /// reached through it.
    fn probe(&self, set: &CollisionSet, feet: Vector3, reach: f32) -> Option<Probe> {
        let ground =
            Contacts::Ground { slope: self.settings.max_slope, without_slides: self.settings.slides_are_steep };
        let mut drop = 0.03_f32;
        while drop <= reach + 0.03 + 1e-4 {
            let test = feet - Vector3::new(0.0, drop, 0.0);
            drop += 0.05;
            if self.capsule.deepest(set, test, ALLOWANCE, Contacts::All).is_none() {
                continue;
            }
            let contact = self.capsule.deepest(set, test, ALLOWANCE, ground)?;
            let lift = (contact.depth - ALLOWANCE * 0.5) / contact.normal.y.max(0.2);
            return Some(Probe {
                feet: test + Vector3::new(0.0, lift, 0.0),
                ground: Ground { normal: contact.normal, material: contact.material },
                point: contact.point,
            });
        }
        None
    }

    /// Up, across and down onto a step.
    fn step_up(&self, set: &CollisionSet, start: Vector3, across: Vector3) -> Option<Vector3> {
        let height = self.settings.step_height;
        let mut slide = Slide { feet: start, velocity: Vector3::ZERO, has_touched_ground: false };
        self.slide(set, &mut slide, Vector3::new(0.0, height, 0.0), false);
        let raised = slide.feet.y - start.y;
        if raised < height * 0.5 {
            return None;
        }
        self.slide(set, &mut slide, across, true);
        let Probe { feet, point, .. } = self.probe(set, slide.feet, raised + 0.05)?;
        // On the step, not back in front of it, and not on something higher
        let is_on_step = feet.y >= start.y + 0.02 && point.y - start.y <= height + 0.01;
        (is_on_step && !self.capsule.overlaps(set, feet, ALLOWANCE * 2.5)).then_some(feet)
    }
}

/// Where a player can stand that is put where the camera looks (`FindStandingSpot`): there, or below it when that is a
/// wall. `None` when nothing is there.
pub fn find_standing_spot(
    world: &CollisionSet,
    capsule: &Capsule,
    settings: &MoveSettings,
    eye: Vector3,
    direction: Vector3,
    max_distance: f32,
) -> Option<StandingSpot> {
    let target = world.ray_cast(eye, direction, max_distance)?;
    let ground = if settings.can_stand_on(&target) {
        Some(target.clone())
    } else {
        let back = target.point + target.normal * (capsule.radius() + 0.1);
        let below = world.ray_cast(back + Vector3::new(0.0, 0.25, 0.0), -Vector3::UNIT_Y, 200.0);
        below.filter(|hit| settings.can_stand_on(hit))
    };
    let feet = ground.and_then(|ground| {
        let start = ground.point + Vector3::new(0.0, 0.01, 0.0);
        let (feet, is_free) = capsule.depenetrate(world, start, ALLOWANCE, 8);
        (is_free && start.distance(feet) <= capsule.radius()).then_some(feet)
    });
    Some(StandingSpot { target, feet })
}

fn horizontal(v: Vector3) -> f32 {
    (v.x * v.x + v.z * v.z).sqrt()
}

fn at_most_one(v: Vector3) -> Vector3 {
    if v.length_squared() > 1.0 {
        v.normalize()
    } else {
        v
    }
}

fn towards(from: Vector3, to: Vector3, step: f32) -> Vector3 {
    let way = to - from;
    let length = way.length();
    if length <= step || length < 1e-6 {
        to
    } else {
        from + way / length * step
    }
}
