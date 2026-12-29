//! AssetVariantColourShift applies HSV to the stored sRGB bytes. Rebuild
//! from the source on each application, so repeated previews do not compound.
use sb_assets::{tpf::Texture, Tpf};
use sb_contract::{AppError, Result};
use sb_texture::{dds::HeaderStyle, decode_dds, encode_image, get_info, EncodeRequest};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(default, rename_all = "PascalCase")]
pub(super) struct Shift {
    pub hue: f32,
    pub saturation: f32,
    pub value: f32,
    pub suffixes: Vec<String>,
}
impl Default for Shift {
    fn default() -> Self {
        Self { hue: 0., saturation: 1., value: 1., suffixes: vec!["_a".into()] }
    }
}

impl Shift {
    pub fn identity(&self) -> bool {
        self.hue.abs() < 0.01 && (self.saturation - 1.).abs() < 0.001 && (self.value - 1.).abs() < 0.001
    }
    pub fn uses(&self, suffix: &str) -> bool {
        self.suffixes.iter().any(|s| s.eq_ignore_ascii_case(suffix))
    }
    fn pixel(&self, pixel: &mut [u8]) {
        let r = pixel[0] as f32 / 255.;
        let g = pixel[1] as f32 / 255.;
        let b = pixel[2] as f32 / 255.;
        let max = r.max(g.max(b));
        let delta = max - r.min(g.min(b));
        let hue = if delta <= 1e-6 {
            0.
        } else if max == r {
            60. * (((g - b) / delta) % 6.)
        } else if max == g {
            60. * ((b - r) / delta + 2.)
        } else {
            60. * ((r - g) / delta + 4.)
        };
        let s = if max <= 1e-6 { 0. } else { delta / max };
        let h = ((hue + self.hue) % 360. + 360.) % 360.;
        let value = (max * self.value).clamp(0., 1.);
        let c = value * (s * self.saturation).clamp(0., 1.);
        let x = c * (1. - (h / 60. % 2. - 1.).abs());
        let m = value - c;
        let rgb = if h < 60. {
            [c, x, 0.]
        } else if h < 120. {
            [x, c, 0.]
        } else if h < 180. {
            [0., c, x]
        } else if h < 240. {
            [0., x, c]
        } else if h < 300. {
            [x, 0., c]
        } else {
            [c, 0., x]
        };
        for (channel, v) in pixel.iter_mut().zip(rgb) {
            *channel = ((v + m) * 255.).round_ties_even().clamp(0., 255.) as u8;
        }
    }

    pub fn apply(&self, tpf: &Tpf, texture: &Texture) -> Result<Texture> {
        if self.identity() {
            return Ok(texture.clone());
        }
        let info = get_info(tpf, texture);
        if !info.readable || !sb_texture::is_editable(Some(tpf)) {
            return Err(AppError::invalid(format!("Cannot edit texture {}", texture.name)));
        }
        let error = |e: sb_texture::TextureError| AppError::invalid(format!("{}: {e}", texture.name));
        let mut image = decode_dds(&texture.bytes).map_err(error)?;
        for pixel in image.pixels_mut().as_chunks_mut::<4>().0 {
            self.pixel(pixel)
        }
        let encoded = encode_image(
            image,
            &EncodeRequest {
                format: info.format,
                header: if info.dx10_header { HeaderStyle::Dx10 } else { HeaderStyle::Legacy },
                four_cc: info.four_cc,
                mip_levels: info.mip_levels.max(1) as usize,
                size: None,
            },
        )
        .map_err(error)?;
        let mut copy = texture.clone();
        copy.bytes = encoded.dds.into();
        Ok(copy)
    }
}

pub(super) fn suffix(name: &str) -> &str {
    let Some((_, end)) = name.rsplit_once('_') else { return "" };
    let tail = if end.as_bytes().first().is_some_and(u8::is_ascii_digit) { &end[1..] } else { end };
    if (1..=2).contains(&tail.len()) && tail.bytes().all(|c| c.is_ascii_alphabetic()) {
        &name[name.len() - end.len() - 1..]
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Case {
        raw: u32,
        shifted: u32,
        hue: f32,
        saturation: f32,
        value: f32,
    }
    #[test]
    fn reference_colours_include_alpha_and_hue_wrap() {
        let cases: Vec<Case> = serde_json::from_str(include_str!("../../tests/fixtures/variant/colour.json")).unwrap();
        assert_eq!(cases.len(), 640);
        for c in cases {
            let mut data = c.raw.to_le_bytes();
            Shift { hue: c.hue, saturation: c.saturation, value: c.value, ..Default::default() }.pixel(&mut data);
            assert_eq!(data, c.shifted.to_le_bytes());
        }
        assert_eq!(suffix("o1123_c_1an"), "_1an");
        assert_eq!(suffix("o1123_long"), "");
    }

    #[test]
    fn shifted_dds_matches_after_decoding() {
        let (package, _) =
            sb_containers::read_file::<Tpf>(include_bytes!("../../tests/fixtures/variant/tpf.before")).unwrap();
        let shifted = Shift { hue: -33., saturation: 1.25, value: 0.9, ..Default::default() }
            .apply(&package, &package.textures[0])
            .unwrap();
        let wanted = decode_dds(include_bytes!("../../tests/fixtures/variant/colour.dds")).unwrap();
        let actual = decode_dds(&shifted.bytes).unwrap();
        assert_eq!((actual.width(), actual.height()), (wanted.width(), wanted.height()));
        for (a, b) in actual.pixels().iter().zip(wanted.pixels()) {
            assert!(a.abs_diff(*b) <= 2);
        }
    }
}
