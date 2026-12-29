use crate::gpu_core::{read_texture, Gpu};
use crate::scene_pipeline::SceneTarget;
use half::f16;
use sb_contract::{AppError, Result};

/// Material comparison data before tone mapping. Always RGBA, even for the packed three-channel targets.
#[derive(Debug, Clone)]
pub struct MaterialOracleImages {
    pub width: u32,
    pub height: u32,
    pub color: Vec<f32>,
    pub surface: Vec<f32>,
    pub indirect: Vec<f32>,
    pub glow: Vec<f32>,
}

impl MaterialOracleImages {
    pub fn read(gpu: &Gpu, target: &SceneTarget) -> Result<Self> {
        let plane = |view: &wgpu::TextureView| {
            let image = read_texture(gpu, view.texture()).map_err(|e| AppError::internal(e.to_string()))?;
            match image.format {
                wgpu::TextureFormat::Rgba16Float => {
                    Ok(image.bytes.as_chunks::<2>().0.iter().map(|v| f16::from_le_bytes(*v).to_f32()).collect())
                }
                wgpu::TextureFormat::Rg11b10Ufloat => {
                    Ok(image.bytes.as_chunks::<4>().0.iter().flat_map(|v| unpack(u32::from_le_bytes(*v))).collect())
                }
                _ => Err(AppError::internal("Unexpected material target format")),
            }
        };
        let [width, height] = target.size;
        Ok(Self {
            width,
            height,
            color: plane(
                target
                    .opaque_color
                    .as_ref()
                    .ok_or_else(|| AppError::invalid("The frame did not record opaque materials"))?,
            )?,
            surface: plane(target.surface())?,
            indirect: plane(target.indirect())?,
            glow: plane(target.glow())?,
        })
    }
}

/// Each component has the same exponent and bias as binary16. Its unsigned mantissa has 6 or 5 bits.
fn unpack(word: u32) -> [f32; 4] {
    let small = |bits: u32, shift| f16::from_bits((bits as u16) << shift).to_f32();
    [small(word & 0x7ff, 4), small((word >> 11) & 0x7ff, 4), small(word >> 22, 5), 1.0]
}

#[test]
fn packed_float_channels_keep_their_exponents_and_small_values() {
    let one = 15 << 6;
    let two = 16 << 6;
    let half = 14 << 5;
    assert_eq!(unpack(one | (two << 11) | (half << 22)), [1.0, 2.0, 0.5, 1.0]);
    assert_eq!(unpack(1)[0], 2.0_f32.powi(-20));
    assert!(unpack(31 << 6)[0].is_infinite());
}
