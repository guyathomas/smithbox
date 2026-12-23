use super::FxrGame::{self, Ac6, Ds3};
use serde::Serialize;
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum FxrConversionKind {
    /// What is shown is the stored value times the factor.
    Scale,
    /// What is shown is the opposite of the stored bool.
    Invert,
}

/// How fxr-main shows a value of an action in another unit or direction than it is stored in.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FxrConversion {
    pub action: &'static str,
    pub name: &'static str,
    pub kind: FxrConversionKind,
    pub factor: f64,
    /// All components if there is none.
    pub component: Option<usize>,
    /// All games if there are none.
    pub games: &'static [FxrGame],
    pub except_games: &'static [FxrGame],
}

impl FxrConversion {
    pub fn applies_to(&self, game: FxrGame) -> bool {
        (self.games.is_empty() || self.games.contains(&game)) && !self.except_games.contains(&game)
    }

    /// Those for a value of an action in a game. Most have none.
    pub fn of(action: &str, name: &str, game: FxrGame) -> Vec<&'static FxrConversion> {
        CONVERSIONS.iter().filter(|c| c.action == action && c.name == name && c.applies_to(game)).collect()
    }

    fn apply(&self, values: &mut [f64], is_inverse: bool) {
        for (i, value) in values.iter_mut().enumerate() {
            if self.component.is_some_and(|component| component != i) {
                continue;
            }
            *value = match self.kind {
                FxrConversionKind::Scale if is_inverse => *value / self.factor,
                FxrConversionKind::Scale => *value * self.factor,
                FxrConversionKind::Invert => f64::from(*value == 0.0),
            };
        }
    }
}

/// From stored to shown.
pub fn to_display(conversions: &[&FxrConversion], values: &mut [f64]) {
    conversions.iter().for_each(|conversion| conversion.apply(values, false));
}

/// From shown to stored.
pub fn from_display(conversions: &[&FxrConversion], values: &mut [f64]) {
    conversions.iter().for_each(|conversion| conversion.apply(values, true));
}

/// What a component of a curve is multiplied by.
pub fn curve_factor(conversions: &[&FxrConversion], component: usize) -> f64 {
    conversions
        .iter()
        .filter(|c| c.kind == FxrConversionKind::Scale && c.component.is_none_or(|c| c == component))
        .fold(1.0, |factor, c| factor * c.factor)
}

/// The conversions of fxr-main that can be undone. These are left out:
/// - The uniform scale of GPUStandard(Correct)Particle, which loses the Y sizes.
/// - The multipliers of PointLight and SpotLight in DS3, which its files don't have.
/// - The UV of RichModel in ER, which only groups values.
/// - What it does to make files smaller, and its fallbacks.
pub static CONVERSIONS: LazyLock<Vec<FxrConversion>> = LazyLock::new(|| {
    let scale = |action, name, factor| FxrConversion {
        action,
        name,
        kind: FxrConversionKind::Scale,
        factor,
        component: None,
        games: &[],
        except_games: &[],
    };
    let mirror = |action, name| FxrConversion { component: Some(0), ..scale(action, name, -1.0) };
    const DEGREES: f64 = 180.0 / std::f64::consts::PI;
    const SECONDS: f64 = 1.0 / 30.0;

    let mut list = vec![
        mirror("StaticNodeTransform", "offset"),
        mirror("StaticNodeTransform", "rotation"),
        mirror("RandomNodeTransform", "offset"),
    ];
    for action in [
        "ParticleSpeedRandomTurns",
        "NodeAccelerationRandomTurns",
        "ParticleAccelerationRandomTurns",
        "NodeSpeedRandomTurns",
    ] {
        list.push(scale(action, "turnInterval", 1.0 / 50.0));
    }
    for action in [
        "ParticleSpeedPartialFollow",
        "ParticleAccelerationPartialFollow",
        "NodeAccelerationPartialFollow",
        "NodeSpeedPartialFollow",
    ] {
        list.push(scale(action, "turnInterval", 1.0 / 50.0));
        list.push(FxrConversion { kind: FxrConversionKind::Invert, ..scale(action, "followRotation", 1.0) });
    }

    list.push(scale("Distortion", "stirSpeed", DEGREES));
    list.push(scale("GPUStandardParticle", "particleAngularAccelerationZ", DEGREES));
    list.push(scale("GPUStandardCorrectParticle", "particleAngularAccelerationZ", DEGREES));

    for action in ["PointLight", "SpotLight", "WindForce", "GravityForce", "TurbulenceForce"] {
        list.push(scale(action, "fadeOutTime", SECONDS));
    }
    list.push(FxrConversion { except_games: &[Ac6], ..scale("Unk10500", "initialSimulationTime", SECONDS) });
    for action in ["GPUStandardParticle", "GPUStandardCorrectParticle"] {
        for name in ["emissionIntervalMin", "emissionIntervalMax", "particleDuration", "particleRandomTurnIntervalMax"]
        {
            list.push(scale(action, name, SECONDS));
        }
    }
    for action in ["GPUSparkParticle", "GPUSparkCorrectParticle"] {
        for name in ["emissionInterval", "emissionIntervalMin", "emissionIntervalMax", "particleDuration"] {
            list.push(scale(action, name, SECONDS));
        }
    }

    // DS3 has colors from 0 to 255 instead
    for name in ["diffuseMultiplier", "specularMultiplier"] {
        list.push(FxrConversion { except_games: &[Ds3], ..scale("SpotLight", name, 0.1) });
    }
    for name in ["diffuseColor", "specularColor"] {
        list.push(FxrConversion { games: &[Ds3], ..scale("SpotLight", name, 1.0 / 255.0) });
    }
    list
});
