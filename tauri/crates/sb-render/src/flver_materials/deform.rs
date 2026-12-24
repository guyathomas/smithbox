//! How a material moves its vertices

use sb_resources::material_definitions::{Deformer, MaterialDefinition};

/// The entry that the vertex shader reads, without its textures
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Deform {
    pub amplitude: f32,
    /// Frames a second, cycles a second, or for wind how much the phase differs from place to place
    pub rate: f32,
    pub extra: [f32; 4],
    pub direction: [f32; 4],
}

impl Deform {
    pub fn new(definition: &MaterialDefinition) -> Self {
        // An energy effect moves by TEXCOORD4 along the normal, more where a noise is bright that scrolls by
        if let (Deformer::Laser, Some(laser)) = (definition.deformer, &definition.laser) {
            let scroll = laser.value2("DisplaceScroll");
            let direction = laser.value3("Displace");
            return Self {
                amplitude: laser.value("DisplaceNoise"),
                rate: laser.value("Speed"),
                extra: [scroll.x, scroll.y, 1.0, 1.0],
                direction: [direction.x, direction.y, direction.z, 0.0],
            };
        }

        use Deformer as D;
        let params = &definition.deformer_params;
        let value = |role: &str| params.first(role, 0.0);
        // Some animations have nothing that scales them
        let is_animation = matches!(definition.deformer, D::Vat | D::VatLoop | D::VatFrame);
        let rate = match definition.deformer {
            D::Vat | D::VatLoop | D::Birds => "FrameRate",
            D::WindPivot => "Phase",
            _ => "Speed",
        };
        let mut deform = Self {
            amplitude: params.first("Amplitude", if is_animation { 1.0 } else { 0.0 }),
            rate: value(rate),
            ..Self::default()
        };
        if let Some([x, y, z, ..]) = params.get("Direction") {
            deform.direction = [*x, *y, *z, value("Phase")];
        }
        match definition.deformer {
            D::Birds => {
                let if_used = |switch, role| if value(switch) != 0.0 { value(role) } else { 0.0 };
                deform.extra = [value("Speed"), value("Offset"), if_used("UseSpin", "Spin"), if_used("UseBob", "Bob")];
                deform.direction[3] = value("Roll");
            }
            D::DirectionalWave => {
                if let (Some([x, y, z, ..]), Some([scale_x, _, scale_z, ..])) =
                    (params.get("Wave"), params.get("WaveScale"))
                {
                    deform.extra[2] = x * (scale_x + 1.0);
                    deform.extra[3] = z * (scale_z + 1.0);
                    deform.direction[3] = y * z;
                }
                deform.extra[0] = value("NoisePhase0") + value("NoisePhase1");
                deform.extra[1] = params.first("NoiseScale", 1.0);
            }
            _ => {}
        }
        deform
    }

    /// How far it may move a vertex, for the bounds
    pub fn reach(&self, deformer: Deformer) -> f32 {
        let amplitude = self.amplitude.abs();
        let length = |numbers: &[f32]| numbers.iter().map(|n| n * n).sum::<f32>().sqrt();
        match deformer {
            Deformer::None => 0.0,
            // Only its texture says how far it goes. All that were seen are under 1.
            Deformer::Vat | Deformer::VatLoop => amplitude * 2.0,
            // Cloth and flags of cutscenes go up to 4.2 in Elden Ring
            Deformer::VatFrame => 5.0,
            Deformer::Laser => length(&self.direction[..3]) * (1.0 + amplitude),
            Deformer::Sway => amplitude * length(&self.direction),
            // The whole flight goes around the model
            Deformer::Birds => amplitude * length(&self.direction[..3]) + 2.0,
            // The settings of the view say how strong the wind is
            _ => 1.0,
        }
    }
}
