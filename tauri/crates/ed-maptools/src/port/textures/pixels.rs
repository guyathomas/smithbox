//! Convert DS3 reflectance to a metalness mask, recolor the albedo in linear space,
//! and extract Sekiro's blend masks. Channel arithmetic precedes mip generation.
use super::{
    codec::{codec, decode},
    source::Sources,
};
use sb_assets::tpf::{Dds, DxgiFormat};
use sb_contract::{AppError, Result};
use sb_texture::{dds::HeaderStyle, encode_image, EncodeRequest, Image};

fn linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}
fn srgb(v: f32) -> f32 {
    if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}
fn value(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.).round_ties_even() as u8
}
fn luma([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}
fn metallic(ramp: [f32; 2], rgb: [f32; 3]) -> f32 {
    let t = ((luma(rgb) - ramp[0]) / (ramp[1] - ramp[0])).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn constant(name: &str) -> Option<[u8; 3]> {
    let parts: Vec<_> = name.split('_').collect();
    let [prefix, r, g, b, suffix] = parts.as_slice() else { return None };
    if !prefix.eq_ignore_ascii_case("Reflectance") || !suffix.eq_ignore_ascii_case("r") {
        return None;
    }
    let channel = |s: &str| if s.len() == 3 && s.bytes().all(|v| v.is_ascii_digit()) { s.parse().ok() } else { None };
    Some([channel(r)?, channel(g)?, channel(b)?])
}

pub struct Specular {
    width: usize,
    height: usize,
    rgb: Vec<[f32; 3]>,
}
impl Specular {
    pub fn load(textures: &Sources, name: &str) -> Result<Option<Self>> {
        let read = textures.get(name)?;
        if let Some(texture) = read {
            let header = Dds::from_bytes(&texture.bytes)?;
            let is_srgb = header.header10.as_ref().is_none_or(|h| sb_texture::is_srgb(h.dxgi_format));
            if let Ok(img) = decode(&texture.bytes) {
                let channel = |c: u8| {
                    let x = c as f32 / 255.;
                    if is_srgb {
                        linear(x)
                    } else {
                        x
                    }
                };
                let rgb = img
                    .pixels()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| [channel(p[0]), channel(p[1]), channel(p[2])])
                    .collect();
                return Ok(Some(Self { width: img.width(), height: img.height(), rgb }));
            }
        }
        Ok(constant(name).map(|rgb| Self { width: 1, height: 1, rgb: vec![rgb.map(|v| linear(v as f32 / 255.))] }))
    }
    pub fn is_metal(&self, threshold: f32, coverage: f32) -> bool {
        let above = self.rgb.iter().filter(|&&p| luma(p) > threshold).count();
        above as f32 / self.rgb.len() as f32 >= coverage
    }
    pub fn mask(&self, ramp: [f32; 2]) -> Result<(Vec<u8>, f64)> {
        mask(self.width, self.height, |i| metallic(ramp, self.rgb[i]))
    }
    pub fn recolor(&self, ramp: [f32; 2], source: &[u8]) -> Result<Vec<u8>> {
        let header = Dds::from_bytes(source)?;
        let mut img = decode(source)?.reinterpret(DxgiFormat::R8G8B8A8_UNORM_SRGB).map_err(codec)?;
        let (width, height) = (img.width(), img.height());
        for (i, pixel) in img.pixels_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (i % width, i / width);
            let spec = self.rgb[(y * self.height / height) * self.width + x * self.width / width];
            let m = metallic(ramp, spec);
            for (channel, f0) in pixel.iter_mut().zip(spec) {
                *channel = value(srgb(linear(*channel as f32 / 255.) * (1. - m) + f0 * m));
            }
        }
        let request = if let Some(ext) = header.header10 {
            EncodeRequest { format: ext.dxgi_format, header: HeaderStyle::Dx10, ..Default::default() }
        } else {
            let four = header.ddspf.dw_four_cc;
            let dxgi = match four.as_str() {
                "DXT5" => 78,
                "DXT3" => 75,
                _ => 72,
            };
            EncodeRequest {
                format: DxgiFormat(dxgi),
                header: HeaderStyle::Legacy,
                four_cc: Some(four),
                ..Default::default()
            }
        };
        Ok(encode_image(img, &request).map_err(codec)?.dds)
    }
}

fn mask(width: usize, height: usize, sample: impl Fn(usize) -> f32) -> Result<(Vec<u8>, f64)> {
    let (w, h) = (width.max(4), height.max(4));
    let mut pixels = Vec::with_capacity(w * h * 4);
    let mut sum = 0.0;
    for y in 0..h {
        for x in 0..w {
            let v = value(sample((y * height / h) * width + x * width / w));
            pixels.extend_from_slice(&[v, v, v, 255]);
            sum += v as f64 / 255.;
        }
    }
    let image = Image::rgba8(w, h, pixels).map_err(codec)?;
    let request = EncodeRequest { format: DxgiFormat::BC4_UNORM, four_cc: Some("ATI1".into()), ..Default::default() };
    Ok((encode_image(image, &request).map_err(codec)?.dds, sum / (w * h) as f64))
}

pub fn channel(source: &[u8], weights: [f32; 3], curve: f32) -> Result<(Vec<u8>, f64)> {
    if !curve.is_finite() || !weights.iter().all(|c| c.is_finite()) {
        return Err(AppError::invalid("Invalid blend mask weights."));
    }
    let image = decode(source)?;
    mask(image.width(), image.height(), |i| {
        let pixel = &image.pixels()[i * 4..];
        let c = ((pixel[0] as f32 * weights[0] + pixel[1] as f32 * weights[1] + pixel[2] as f32 * weights[2]) / 255.)
            .clamp(0., 1.);
        if curve > 0. {
            let k = curve * (c + 0.01);
            k / (1. + k)
        } else {
            c
        }
    })
}
