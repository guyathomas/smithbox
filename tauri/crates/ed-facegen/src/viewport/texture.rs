//! Combine signed EGT modes with the base BMP from the game's face bundle.
//! Change the contents of a single slot as sliders move.
use std::sync::Arc;

use ed_preview::composition::{FaceGenFiles, Image};
use sb_facegen::Egt;
use sb_render::textures::{TextureKind, TextureSlot, TextureTables};

#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub base: String,
    pub coefficients: Vec<f32>,
}

#[derive(Default)]
pub struct Texture {
    slot: Option<TextureSlot>,
    built: Option<Recipe>,
}
impl Texture {
    pub fn update(
        &mut self,
        tables: &Arc<TextureTables>,
        files: &FaceGenFiles,
        recipe: &Recipe,
    ) -> Result<Option<u16>, String> {
        if self.built.as_ref() == Some(recipe) {
            return Ok(self.slot.as_ref().map(TextureSlot::index));
        }
        let (Some(egt), Some(image)) = (files.texture(), files.image(&recipe.base)) else { return Ok(None) };
        let Some(rgba) = build(egt, &image, &recipe.coefficients) else { return Ok(None) };
        if self.slot.is_none() {
            self.slot = tables.reserve(TextureKind::D2)
        }
        let slot = self.slot.as_ref().ok_or_else(|| "No texture slot available for the face".to_string())?;
        slot.fill_srgb("FaceGen", image.width, image.height, rgba).map_err(|error| error.to_string())?;
        self.built = Some(recipe.clone());
        Ok(Some(slot.index()))
    }
}

fn build(egt: &Egt, image: &Image, coefficients: &[f32]) -> Option<Vec<u8>> {
    let size = (image.width as usize).checked_mul(image.height as usize)?;
    if egt.width as u32 != image.width || egt.height as u32 != image.height || size.checked_mul(3)? != image.rgb.len() {
        return None;
    }
    let mut sum: Vec<f32> = image.rgb.iter().copied().map(f32::from).collect();
    for (&coefficient, mode) in coefficients.iter().zip(&egt.symmetric_modes) {
        let c = coefficient * mode.scale;
        if c == 0. {
            continue;
        }
        if mode.red.len() != size || mode.green.len() != size || mode.blue.len() != size {
            return None;
        }
        for (index, texel) in sum.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            texel[0] += c * f32::from(mode.red[index]);
            texel[1] += c * f32::from(mode.green[index]);
            texel[2] += c * f32::from(mode.blue[index]);
        }
    }
    let mut rgba = Vec::with_capacity(size.checked_mul(4)?);
    for texel in sum.as_chunks::<3>().0 {
        rgba.extend(texel.map(|channel| (channel + 0.5).clamp(0., 255.) as u8));
        rgba.push(255);
    }
    Some(rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_facegen::egt::Mode;
    #[test]
    fn texture_uses_signed_modes_before_clamping_and_rounding() {
        let mut image = Image { width: 2, height: 1, rgb: vec![255, 10, 20, 3, 4, 5] };
        let egt = Egt {
            width: 2,
            height: 1,
            symmetric_modes: vec![
                Mode { scale: 0.25, red: vec![4, -10], green: vec![5, 6], blue: vec![6, 7] },
                Mode { scale: 1., red: vec![3, 1], green: vec![100, -1], blue: vec![-1, 0] },
            ],
            ..Egt::default()
        };
        assert_eq!(build(&egt, &image, &[2., -1.]).unwrap(), [254, 0, 24, 255, 0, 8, 9, 255]);
        assert_eq!(build(&egt, &image, &[0.]).unwrap(), [255, 10, 20, 255, 3, 4, 5, 255]);
        image.width = 1;
        assert!(build(&egt, &image, &[]).is_none());
    }
}
