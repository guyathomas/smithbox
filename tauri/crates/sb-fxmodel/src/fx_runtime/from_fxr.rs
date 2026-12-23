//! Definitions from an FXR.

use super::read::Values;
use super::{
    FxAppearance, FxAppearanceDef, FxBillboardDef, FxConfigDef, FxEffectDef, FxEmitterKind, FxForceDef,
    FxGpuParticleDef, FxLensFlareDef, FxLightDef, FxLightShaftDef, FxLineDef, FxModelDef, FxMoveKind, FxNodeDef,
    FxNodeKind, FxProxyTarget, FxShapeKind, FxSpreadKind, FxStateLogic, FxTerminationKind, FxTracerDef,
};
use crate::fx_model::{ConfigIds, ItemId, NodeIds};
use indexmap::IndexMap;
use sb_fx::fxr3::{Fxr, FxrAction, FxrActionDef, FxrActionView, FxrConfig, FxrGame, FxrNode, FxrSchema};
use std::collections::VecDeque;
use std::sync::Arc;

impl FxEffectDef {
    /// The ids are those of the effect's root. What the schema doesn't know or doesn't fit it is left out.
    pub fn from_fxr(schema: &FxrSchema, game: FxrGame, fxr: &Fxr, ids: &NodeIds) -> Self {
        let mut reader = Reader { schema, game, untyped_actions: 0 };
        Self {
            id: fxr.id,
            states: FxStateLogic::Fxr(fxr.states.clone()),
            root: reader.nodes(&fxr.root, ids),
            untyped_actions: reader.untyped_actions,
            unmapped: IndexMap::new(),
        }
    }
}

/// The map from states to configs of an FXR node. None if it has none.
pub fn state_config_map(node: &FxrNode) -> Option<&[i32]> {
    let action = node.actions.iter().find(|action| action.r#type == 199)?;
    Some(action.section10s.first().map_or(&[], Vec::as_slice))
}

struct Reader<'a> {
    schema: &'a FxrSchema,
    game: FxrGame,
    untyped_actions: usize,
}

impl Reader<'_> {
    /// A node with all below it, without recursion, as effects can be deep.
    fn nodes(&mut self, root: &FxrNode, ids: &NodeIds) -> Arc<FxNodeDef> {
        // Every node comes before its children, which are next to each other
        let mut list = vec![(root, Some(ids))];
        let mut counts = Vec::new();
        while let Some(&(node, ids)) = list.get(counts.len()) {
            list.extend(
                node.children.iter().enumerate().map(|(i, child)| (child, ids.and_then(|n| n.children.get(i)))),
            );
            counts.push(node.children.len());
        }

        // From the last node to the first, the front of the queue always has the children of the next one
        let mut made = VecDeque::new();
        for ((node, ids), count) in list.into_iter().zip(counts).rev() {
            let mut children: Vec<_> = made.drain(..count).collect();
            children.reverse();
            made.push_back(self.node(node, ids, children));
        }
        made.pop_front().unwrap_or_default()
    }

    fn node(&mut self, node: &FxrNode, ids: Option<&NodeIds>, children: Vec<Arc<FxNodeDef>>) -> Arc<FxNodeDef> {
        let kind = match node.r#type {
            2000 => FxNodeKind::Root,
            2001 => FxNodeKind::Proxy,
            2002 => FxNodeKind::LevelsOfDetail,
            2200 => FxNodeKind::Basic,
            2202 => FxNodeKind::NodeEmitter,
            _ => FxNodeKind::Unknown,
        };
        let reference = node.actions.iter().find(|action| action.r#type == 132);
        let target = reference.and_then(|action| action.fields1.first()).map(|&id| FxProxyTarget::Effect(id as i32));
        let configs = node.configs.iter().enumerate();
        Arc::new(FxNodeDef {
            source: ids.map(|ids| ids.id),
            kind,
            children,
            configs: configs
                .map(|(i, config)| self.config(node, ids, config, ids.and_then(|ids| ids.configs.get(i))))
                .collect(),
            state_map: state_config_map(node).map(<[i32]>::to_vec),
            proxy: target.filter(|_| kind == FxNodeKind::Proxy),
        })
    }

    /// The node's own actions count as the first ones of each config.
    fn config(
        &mut self,
        node: &FxrNode,
        node_ids: Option<&NodeIds>,
        config: &FxrConfig,
        ids: Option<&ConfigIds>,
    ) -> FxConfigDef {
        let mut def = FxConfigDef { source: ids.map(|ids| ids.id), ..FxConfigDef::default() };
        let node_ids = node_ids.map_or(&[][..], |ids| &ids.actions);
        let ids = ids.map_or(&[][..], |ids| &ids.actions);
        for (actions, ids) in [(&node.actions, node_ids), (&config.actions, ids)] {
            for (i, action) in actions.iter().enumerate() {
                self.action(&mut def, action, ids.get(i).copied());
            }
        }
        def
    }

    fn action(&mut self, config: &mut FxConfigDef, action: &FxrAction, id: Option<ItemId>) {
        let view = FxrActionView::new(self.schema, action, self.game);
        let Some(def) = view.definition() else { return };
        if !view.is_typed() {
            self.untyped_actions += 1;
            return;
        }
        let values = Values { view };
        match def.slot.as_deref() {
            Some("Appearance") => config.appearances.push(appearance(&values, def, id)),
            Some(slot) => config.read_slot(slot, &def.name, &values),
            None => {}
        }
    }
}

fn appearance(values: &Values, def: &FxrActionDef, source: Option<ItemId>) -> FxAppearanceDef {
    let content = match values.view.action.r#type {
        600 | 603 | 604 | 607 | 608 => FxBillboardDef::read(values).map(|def| FxAppearance::Billboard(def.into())),
        606 | 10012 => Some(FxAppearance::Tracer(FxTracerDef::read(values).into())),
        601 | 602 => Some(FxAppearance::Line(FxLineDef::read(values).into())),
        605 | 10015 => Some(FxAppearance::Model(FxModelDef::read(values).into())),
        609 | 11000 => Some(FxAppearance::Light(FxLightDef::read(values).into())),
        10000 | 10001 | 10008 | 10009 => Some(FxAppearance::GpuParticles(FxGpuParticleDef::read(values).into())),
        10003 => Some(FxAppearance::LightShaft(FxLightShaftDef::read(values).into())),
        10014 => Some(FxAppearance::LensFlare(FxLensFlareDef::read(values).into())),
        _ => FxForceDef::read(values, &def.name).map(|def| FxAppearance::Force(def.into())),
    };
    FxAppearanceDef {
        source,
        name: def.name.clone(),
        is_particle: def.is_particle,
        content: content.unwrap_or_default(),
    }
}

impl FxConfigDef {
    fn read_slot(&mut self, slot: &str, name: &str, values: &Values) {
        match slot {
            "NodeAttributes" => {
                self.duration = values.property("duration").or(self.duration.take());
                self.delay = values.float("delay", 0.0);
                self.attachment = values.int("attachment", 1);
            }
            "LevelsOfDetailThresholds" => {
                self.duration = values.property("duration").or(self.duration.take());
                self.lod_thresholds = Some([0, 1, 2, 3, 4].map(|i: usize| values.int(&format!("threshold{i}"), 10000)));
            }
            "NodeTransform" => {
                self.offset = values.vector3("offset");
                self.rotation = values.vector3("rotation");
                self.offset_variance = values.vector3("offsetVariance");
                self.rotation_variance = values.vector3("rotationVariance");
            }
            "NodeMovement" => self.read_node_movement(name, values),
            "Emitter" => self.read_emitter(name, values),
            "NodeSelector" => {
                let weights = || values.view.get_section10("weights").ok().flatten().cloned();
                self.select_weights = if name == "SelectRandomNode" { weights() } else { None };
            }
            "EmitterShape" => self.read_shape(name, values),
            "DirectionSpread" => self.read_spread(name, values),
            "ParticleAttributes" => {
                self.particle_duration = values.property("duration").or(self.particle_duration.take());
                self.particle_attachment = values.int("attachment", 1);
            }
            "ParticleModifier" => {
                self.particle_speed = values.property("speed");
                self.particle_scale_x = values.property("scaleX");
                self.particle_scale_y = values.property("scaleY");
                self.particle_scale_z = values.property("scaleZ");
                self.particle_color = values.property("color");
                self.uniform_scale = values.bool("uniformScale", false);
            }
            "ParticleMovement" => self.read_particle_movement(name, values),
            "NodeForceMovement" => {
                let (kind, value, multiplier) = read_force_movement(name == "NodeForceSpeed", values);
                self.node_force_move = kind;
                self.node_force_value = value;
                self.node_force_multiplier = multiplier;
            }
            "ParticleForceMovement" => {
                let (kind, value, multiplier) = read_force_movement(name == "ParticleForceSpeed", values);
                self.particle_force_move = kind;
                self.particle_force_value = value;
                self.particle_force_multiplier = multiplier;
            }
            "Termination" => {
                self.termination = match name {
                    "FadeTermination" => FxTerminationKind::Fade,
                    "InstantTermination" => FxTerminationKind::Instant,
                    _ => FxTerminationKind::Simulate,
                };
                self.fade_duration = values.property("duration");
            }
            _ => {}
        }
    }

    /// The variants with random turns or a spin, or that partly follow the parent, move like the plain ones.
    fn read_node_movement(&mut self, name: &str, values: &Values) {
        match name {
            "NodeTranslation" => self.node_translation = values.property("translation"),
            "NodeSpin" => self.node_spin = values.angular_speed(),
            _ => {
                self.node_move = if name.starts_with("NodeAcceleration") {
                    FxMoveKind::Acceleration
                } else if name.starts_with("NodeSpeed") {
                    FxMoveKind::Speed
                } else {
                    FxMoveKind::None
                };
                self.node_speed_z = values.property("speedZ");
                self.node_speed_multiplier_z = values.property("speedMultiplierZ");
                self.node_acceleration_z = values.property("accelerationZ");
                self.node_acceleration_multiplier_z = values.property("accelerationMultiplierZ");
                self.node_acceleration_y = values.property("accelerationY");
            }
        }
    }

    fn read_emitter(&mut self, name: &str, values: &Values) {
        self.emitter = match name {
            "OneTimeEmitter" => FxEmitterKind::OneTime,
            "PeriodicEmitter" => FxEmitterKind::Periodic,
            "EqualDistanceEmitter" => FxEmitterKind::EqualDistance,
            _ => FxEmitterKind::None,
        };
        self.interval = values.property("interval");
        self.per_emission = values.property("perEmission");
        self.total_emissions = values.property("totalEmissions");
        self.max_concurrent = values.property("maxConcurrent");
        self.threshold = values.property("threshold");
    }

    fn read_shape(&mut self, name: &str, values: &Values) {
        self.shape = match name {
            "DiskEmitterShape" => FxShapeKind::Disk,
            "RectangleEmitterShape" => FxShapeKind::Rectangle,
            "SphereEmitterShape" => FxShapeKind::Sphere,
            "BoxEmitterShape" => FxShapeKind::Box,
            "CylinderEmitterShape" => FxShapeKind::Cylinder,
            _ => FxShapeKind::Point,
        };
        self.shape_radius = values.property("radius");
        self.shape_size_x = values.property("sizeX");
        self.shape_size_y = values.property("sizeY");
        self.shape_size_z = values.property("sizeZ");
        self.shape_height = values.property("height");
        self.shape_distribution = values.property("distribution");
        self.direction = values.int("direction", 0);
        self.emit_inside = values.bool("emitInside", false);
        self.cylinder_y_axis = values.bool("yAxis", false);
    }

    fn read_spread(&mut self, name: &str, values: &Values) {
        self.spread = match name {
            "CircularSpread" => FxSpreadKind::Circular,
            "EllipticalSpread" => FxSpreadKind::Elliptical,
            "RectangularSpread" => FxSpreadKind::Rectangular,
            _ => FxSpreadKind::None,
        };
        self.spread_angle = values.property("angle");
        self.spread_angle_x = values.property("angleX");
        self.spread_angle_y = values.property("angleY");
        self.spread_distribution = values.property("distribution");
    }

    fn read_particle_movement(&mut self, name: &str, values: &Values) {
        self.particle_move = if name.starts_with("ParticleAcceleration") {
            FxMoveKind::Acceleration
        } else if name.starts_with("ParticleSpeed") {
            FxMoveKind::Speed
        } else {
            FxMoveKind::None
        };
        self.particle_gravity = values.property("gravity");
        self.particle_move_speed = values.property("speed");
        self.particle_move_speed_multiplier = values.property("speedMultiplier");
        self.particle_acceleration = values.property("acceleration");
        self.particle_acceleration_multiplier = values.property("accelerationMultiplier");
        let follows = name.contains("PartialFollow");
        self.particle_follow_factor = if follows { values.property("followFactor") } else { None };
        self.particle_follow_rotation = values.bool("followRotation", true);
    }
}

type ForceMovement = (FxMoveKind, Option<super::FxValue>, Option<super::FxValue>);

fn read_force_movement(is_speed: bool, values: &Values) -> ForceMovement {
    if is_speed {
        (FxMoveKind::Speed, values.property("speed"), values.property("speedMultiplier"))
    } else {
        (FxMoveKind::Acceleration, values.property("acceleration"), values.property("accelerationMultiplier"))
    }
}
