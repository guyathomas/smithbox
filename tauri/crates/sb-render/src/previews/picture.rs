use half::f16;
use wgpu::{Texture, TextureFormat, TextureUsages, TextureView};

use crate::gpu_core::{read_texture, Gpu, ReadError};
use crate::presenter::TARGET_FORMAT;
use crate::scene_pipeline::{create_texture, SceneTarget};

/// A picture that was drawn, off the graphics card
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Four bytes for each pixel, from the top left. Nothing is transparent.
    pub rgba: Vec<u8>,
}

impl Picture {
    /// What pictures are drawn into, to be [read](Self::read)
    pub(crate) fn target(gpu: &Gpu, size: [u32; 2]) -> Option<Texture> {
        let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC;
        Some(create_texture(gpu, "picture", size, TARGET_FORMAT, usage)?.texture().clone())
    }

    /// Waits until it is drawn
    pub(crate) fn read(gpu: &Gpu, target: &Texture) -> Result<Self, ReadError> {
        let mut rgba = read_texture(gpu, target)?.bytes;
        // Drawing leaves something there that nobody sees
        rgba.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel[3] = 255);
        Ok(Self { width: target.width(), height: target.height(), rgba })
    }

    pub fn to_png(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let written = encoder.write_header().and_then(|mut writer| writer.write_image_data(&self.rgba));
        written.expect("a picture has all its pixels, and writing to memory doesn't fail");
        bytes
    }
}

/// The numbers a frame had before the effects, four for each pixel, to compare materials with pictures of the game. C#:
/// `MaterialOracleImages`.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneImages {
    pub width: u32,
    pub height: u32,
    /// See [`SCENE_FORMATS`](crate::scene_pipeline::SCENE_FORMATS)
    pub color: Vec<f32>,
    pub surface: Vec<f32>,
    pub indirect: Vec<f32>,
    pub glow: Vec<f32>,
}

impl SceneImages {
    pub(crate) fn read(gpu: &Gpu, target: &SceneTarget) -> Result<Self, ReadError> {
        let numbers = |view: &TextureView| -> Result<_, ReadError> {
            let image = read_texture(gpu, view.texture())?;
            Ok(numbers_of(image.format, &image.bytes))
        };
        let [width, height] = target.size;
        Ok(Self {
            width,
            height,
            color: numbers(target.color())?,
            surface: numbers(target.surface())?,
            indirect: numbers(target.indirect())?,
            glow: numbers(target.glow())?,
        })
    }
}

fn numbers_of(format: TextureFormat, bytes: &[u8]) -> Vec<f32> {
    match format {
        TextureFormat::Rgba16Float => {
            bytes.as_chunks::<2>().0.iter().map(|half| f16::from_le_bytes(*half).to_f32()).collect()
        }
        TextureFormat::Rg11b10Ufloat => {
            let pixels = bytes.as_chunks::<4>().0.iter().map(|pixel| u32::from_le_bytes(*pixel));
            pixels
                .flat_map(|v| {
                    [small_float(v & 0x7FF, 6), small_float((v >> 11) & 0x7FF, 6), small_float(v >> 22, 5), 1.0]
                })
                .collect()
        }
        _ => unreachable!("the scene has no {format:?}"),
    }
}

/// A float without a sign, which has five bits of exponent, and this many of the number
fn small_float(bits: u32, digits: u32) -> f32 {
    // It is a half float whose last digits are left out
    f16::from_bits((bits << (10 - digits)) as u16).to_f32()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_the_scene() {
        let halves: Vec<u8> = [1.0, -2.0, 0.5, 65504.0].iter().flat_map(|v| f16::from_f32(*v).to_le_bytes()).collect();
        assert_eq!(numbers_of(TextureFormat::Rgba16Float, &halves), [1.0, -2.0, 0.5, 65504.0]);
        // 1, 1.5 and 2, and then the smallest, infinity and 0.75
        let pixel = |r: u32, g: u32, b: u32| (r | (g << 11) | (b << 22)).to_le_bytes();
        let pixels = [pixel(15 << 6, (15 << 6) + 32, 16 << 5), pixel(1, 31 << 6, (14 << 5) + 16)].concat();
        let smallest = 1.0 / 64.0 / 16384.0;
        let expected = [1.0, 1.5, 2.0, 1.0, smallest, f32::INFINITY, 0.75, 1.0];
        assert_eq!(numbers_of(TextureFormat::Rg11b10Ufloat, &pixels), expected);
    }

    #[test]
    fn pictures_become_files() {
        let picture = Picture { width: 2, height: 1, rgba: vec![1, 2, 3, 255, 4, 5, 6, 255] };
        let file = picture.to_png();
        let mut reader = png::Decoder::new(std::io::Cursor::new(file)).read_info().unwrap();
        let mut rgba = vec![0; 8];
        reader.next_frame(&mut rgba).unwrap();
        assert_eq!(rgba, picture.rgba);
    }
}
