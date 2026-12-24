//! How nodes and particles move, and what emits them.

use super::action::Action;
use super::Builder;
use crate::fx_runtime::{FxArgument, FxAxisSpeed, FxConfigDef, FxMoveKind, FxShapeKind, FxSpreadKind};

use FxArgument::ActiveTime;

impl FxConfigDef {
    /// An action that a node is made with: a transform (a35, and a36 with a random part), a spin (a34) or a movement
    /// (a1), known by the names of its values, which are those of FXR3. (provisional) Two numbers are a range, of which
    /// the first is taken.
    pub(super) fn read_node_action(&mut self, action: &Action) {
        if action.has("offsetX") {
            self.offset = action.vector3("offset");
            self.rotation = action.vector3("rotation");
            if action.has("offsetVarianceX") {
                self.offset_variance = action.vector3("offsetVariance");
                self.rotation_variance = action.vector3("rotationVariance");
            }
        }
        if action.has("angularSpeedX") {
            self.node_spin = ["X", "Y", "Z"].map(|axis| FxAxisSpeed {
                speed: action.angle(&format!("angularSpeed{axis}"), ActiveTime),
                multiplier: action.value(&format!("angularSpeedMultiplier{axis}"), ActiveTime),
            });
        }
        if action.has("accelerationZ") || action.has("speedZ") {
            let accelerates = action.has("accelerationZ");
            self.node_move = if accelerates { FxMoveKind::Acceleration } else { FxMoveKind::Speed };
            self.node_speed_multiplier_z = action.value("speedMultiplierZ", ActiveTime);
            self.node_speed_z = action.value("speedZ", ActiveTime);
            self.node_acceleration_z = action.value("accelerationZ", ActiveTime);
            self.node_acceleration_multiplier_z = action.value("accelerationMultiplierZ", ActiveTime);
            self.node_acceleration_y = action.value("accelerationY", ActiveTime);
        }
    }
}

impl Builder<'_> {
    pub(super) fn read_emitter(&mut self, config: &mut FxConfigDef, action: &Action) {
        let value = |name| action.value(name, ActiveTime);
        match action.type_id {
            28 => {}
            // Cones with two angles: an ellipse and a pyramid with four sides. (provisional) The angles are from the
            // middle to the edge, in degrees, as that of a28.
            33 | 45 => {
                let (x, y) = (value("emitterDegreeX"), value("emitterDegreeY"));
                if x.is_some() || y.is_some() {
                    let is_ellipse = action.type_id == 33;
                    config.spread = if is_ellipse { FxSpreadKind::Elliptical } else { FxSpreadKind::Rectangular };
                    config.spread_angle_x = x.clone().or_else(|| y.clone());
                    config.spread_angle_y = y.or(x);
                }
            }
            29 => {
                config.shape = FxShapeKind::Rectangle;
                let name = if action.has("emitterSize") { "emitterSize" } else { "emitterSizeX" };
                config.shape_size_x = value(name);
                config.shape_size_y.clone_from(&config.shape_size_x);
            }
            30 => {
                config.shape = FxShapeKind::Disk;
                config.shape_radius = value("emitterRadius");
            }
            31 => {
                config.shape = FxShapeKind::Sphere;
                config.shape_radius = value("emitterRadius");
                config.emit_inside = true;
            }
            32 => {
                config.shape = FxShapeKind::Box;
                config.shape_size_x = value("emitterSizeX");
                config.shape_size_y = value("emitterSizeY");
                config.shape_size_z = value("emitterSizeZ");
            }
            other => self.note(format!("emitter a{other}")),
        }

        // (provisional) This angle is from the middle of the cone to its edge, as DS2 turns it into radians by
        // ÷ 90 × π/2. The speed is the one that the particles start with.
        if let Some(degree) = value("emitterDegree") {
            config.spread = FxSpreadKind::Circular;
            config.spread_angle = Some(degree);
        }
        if let Some(speed) = value("emitterSpeed") {
            config.particle_move = FxMoveKind::Speed;
            config.particle_move_speed = Some(speed);
        }

        // Emitters also have what FXR3's ParticleModifier has
        if action.has("particleScaleX") {
            config.particle_scale_x = value("particleScaleX");
            config.particle_scale_y = value("particleScaleY");
            config.particle_scale_z = value("particleScaleZ");
            config.uniform_scale = action.bool("uniformScale");
        }
        if action.has("particleColor") {
            config.particle_color = value("particleColor");
        }
    }

    pub(super) fn read_movement(&mut self, config: &mut FxConfigDef, action: &Action) {
        // (provisional) Gravity pulls down
        if let Some(gravity) = action.aged("gravity") {
            config.particle_gravity = Some(gravity);
        }
        if let Some(speed) = action.aged("speed") {
            config.particle_move_speed = Some(speed);
            config.particle_move_speed_multiplier = action.aged("speedMultiplier");
        }
        config.particle_move = FxMoveKind::Speed;
        // DS1's a55 often has an empty field for the gravity, which loses nothing
        if !action.has("gravity") && !action.has("speed") {
            self.note(format!("movement a{}", action.type_id));
        }
    }
}
