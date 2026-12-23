use sb_io::Vector3;
use sb_settings::settings::{CastOrientation, ImpactSurface, ProjectileEditorSettings, TargetMotion};

/// The setup that bullets are fired in.
#[derive(Debug, Clone, PartialEq)]
pub struct SimulationSettings {
    /// The height above the ground that the first bullet is fired from.
    pub launch_height: f32,
    /// How far above their source that bullets set to start above it begin.
    pub emit_height: f32,
    /// How far around their source bullets can start, in games with no field for it.
    pub fixed_emit_radius: f32,
    /// How far above the target that bullets set to start behind it begin.
    pub behind_target_height: f32,
    /// How far past the target that bullets set to start behind it begin.
    pub behind_target_distance: f32,
    /// The way that the first bullet is pointing. In the game this comes from the casting animation, which the rows know
    /// nothing about, and all of a bullet's angles are relative to it.
    pub orientation: CastOrientation,
    /// Whether bullets land on the ground, rather than falling through it.
    pub ground_collision: bool,
    /// Whether there is a wall.
    pub simulate_wall: bool,
    /// How far in front of the shooter the wall stands.
    pub wall_distance: f32,
    /// The width of the wall, which is centered on the line of fire.
    pub wall_width: f32,
    /// The height of the wall, which stands on the ground.
    pub wall_height: f32,
    /// What the ground and wall are made of. The target always counts as a character.
    pub surface: ImpactSurface,
    /// Whether there is a target, which is what homing bullets need.
    pub simulate_target: bool,
    /// The center of the target.
    pub target_position: Vector3,
    pub target_radius: f32,
    /// How the target moves around its position, which is what shows how well a bullet homes.
    pub motion: TargetMotion,
    pub target_speed: f32,
    /// How far the target moves from its position.
    pub target_range: f32,
    /// Rows can vary their timing and aim, so this keeps a simulation repeatable.
    pub seed: i32,
    /// How long the emitter of the first bullets lasts (the length of the animation's bullet event), during which a volley
    /// with a `shootInterval` fires again. 0 fires once.
    pub emitter_duration: f32,
    /// The range multiplier of the weapon or catalyst that fires the bullets.
    pub distance_scale: f32,
    /// Whether the shooter has the special effect that applies `spBulletDistUpRate`.
    pub distance_up_effect: bool,
}

impl SimulationSettings {
    /// Those of the Projectile Editor, which the Time Act Editor's casts also fly in.
    pub fn of(settings: &ProjectileEditorSettings) -> Self {
        let target = settings.ProjectileEditor_TargetPosition;
        Self {
            launch_height: settings.ProjectileEditor_LaunchHeight,
            emit_height: settings.ProjectileEditor_EmitHeight,
            fixed_emit_radius: settings.ProjectileEditor_FixedEmitRadius,
            behind_target_height: settings.ProjectileEditor_BehindTargetHeight,
            behind_target_distance: settings.ProjectileEditor_BehindTargetDistance,
            orientation: settings.ProjectileEditor_Orientation,
            ground_collision: settings.ProjectileEditor_GroundCollision,
            simulate_wall: settings.ProjectileEditor_SimulateWall,
            wall_distance: settings.ProjectileEditor_WallDistance,
            wall_width: settings.ProjectileEditor_WallWidth,
            wall_height: settings.ProjectileEditor_WallHeight,
            surface: settings.ProjectileEditor_Surface,
            simulate_target: settings.ProjectileEditor_SimulateTarget,
            target_position: Vector3::new(target.x, target.y, target.z),
            target_radius: settings.ProjectileEditor_TargetRadius,
            motion: settings.ProjectileEditor_TargetMotion,
            target_speed: settings.ProjectileEditor_TargetSpeed,
            target_range: settings.ProjectileEditor_TargetRange,
            seed: settings.ProjectileEditor_Seed,
            emitter_duration: settings.ProjectileEditor_EmitterDuration,
            distance_scale: settings.ProjectileEditor_DistanceScale,
            distance_up_effect: settings.ProjectileEditor_DistanceUpEffect,
        }
    }

    pub fn is_target_moving(&self) -> bool {
        self.motion != TargetMotion::Still && self.target_speed > 0.0 && self.target_range > 0.0
    }

    /// How long the target takes to get back to where it started. 0 when it stands still.
    pub fn target_period(&self) -> f32 {
        if self.is_target_moving() {
            std::f32::consts::TAU * self.target_range / self.target_speed
        } else {
            0.0
        }
    }

    /// Where the target is at a point in the simulation, which is a sine wave so that it keeps to its speed through the
    /// middle of its range and slows down to turn around.
    pub fn target_position_at(&self, time: f32) -> Vector3 {
        if !self.is_target_moving() {
            return self.target_position;
        }
        let phase = time * self.target_speed / self.target_range;
        let sine = phase.sin() * self.target_range;
        let offset = match self.motion {
            TargetMotion::Strafe => Vector3::UNIT_X * sine,
            TargetMotion::Advance => Vector3::UNIT_Z * sine,
            _ => Vector3::new(sine, 0.0, phase.cos() * self.target_range),
        };
        self.target_position + offset
    }
}
