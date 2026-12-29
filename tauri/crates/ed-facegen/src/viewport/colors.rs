//! Values for the face, eyes, hair, makeup and decal. The older params use
//! PascalCase suffixes where recent games use an underscore.
use ed_preview::composition::{Faces, FieldRow};
use sb_render::flver_materials::CustomizeValues;
use sb_resources::material_definitions::{Customize, ResolvedSlots};
use std::collections::HashMap;

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Colors(HashMap<String, (i32, f32)>);

#[derive(Default)]
pub struct Look {
    pub color: [f32; 3],
    root_black: Option<f32>,
    white_density: Option<f32>,
    shininess: Option<f32>,
}

impl Look {
    pub fn plain(color: [f32; 3]) -> Self {
        Self { color, ..Self::default() }
    }
}
impl Colors {
    pub fn new(faces: &Faces<'_>, row: FieldRow<'_>) -> Self {
        let mut colors = Self::default();
        for (name, byte) in row.ints() {
            let t = byte.clamp(0, 255) as f32 / 255.;
            let value = faces.amount_range(name).map_or(t, |r| r.min + (r.max - r.min) * t);
            colors.0.entry(name.to_ascii_lowercase()).or_insert((byte, value));
        }
        colors
    }

    fn field(&self, name: &str, suffix: &str) -> Option<&str> {
        for candidate in [format!("{name}_{suffix}"), format!("{name}{suffix}")] {
            if let Some((field, _)) = self.0.get_key_value(&candidate.to_ascii_lowercase()) {
                return Some(field);
            }
        }
        None
    }
    fn value(&self, name: &str, suffix: &str) -> Option<f32> {
        let field = self.field(name, suffix)?;
        Some(self.0[field].1)
    }
    fn rgb(&self, name: &str, prefix: &str) -> Option<[f32; 3]> {
        let red = self.field(name, &format!("{prefix}_R"))?;
        let base = &red[..red.len() - 1];
        Some(['r', 'g', 'b'].map(|channel| self.0.get(&format!("{base}{channel}")).map_or(128. / 255., |v| v.1)))
    }

    pub fn look(&self, name: &str) -> Option<Look> {
        Some(Look {
            color: self.rgb(name, "color")?,
            root_black: self.value(name, "rootBlack"),
            white_density: self.value(name, "whiteDensity"),
            shininess: self.value(name, "shininess"),
        })
    }
    pub fn decal(&self) -> Option<String> {
        let value = self.0[self.field("decal", "partsId")?].0;
        (value > 0).then(|| format!("fg_a_{:04}", 6000_i64 + i64::from(value)))
    }

    pub fn eye(&self, name: &str, wanted: &mut CustomizeValues) {
        let name = name.to_ascii_lowercase();
        let side = if name.contains("left") {
            "eyeL"
        } else if name.contains("right") {
            "eyeR"
        } else {
            return;
        };
        let iris = self.rgb(side, "irisColor");
        let sclera = self.rgb(side, "scleraColor");
        let cataract = self.value(side, "cataract");
        if iris.is_none() && sclera.is_none() && cataract.is_none() {
            return;
        }
        if let Some(rgb) = sclera {
            wanted.color[..3].copy_from_slice(&rgb)
        }
        if let Some(c) = cataract {
            wanted.color[3] = c
        }
        if let Some(rgb) = iris {
            wanted.params[..3].copy_from_slice(&rgb)
        }
        if let Some(rgb) = self.rgb(side, "cataractColor") {
            wanted.extra_a[..3].copy_from_slice(&rgb)
        }
        if let Some(scale) = self.value(side, "irisScale") {
            wanted.extra_a[3] = scale
        }
    }

    pub fn customize(
        &self,
        slots: &ResolvedSlots,
        mode: Customize,
        name: Option<&str>,
        look: &Look,
        wanted: &mut CustomizeValues,
    ) {
        wanted.color[..3].copy_from_slice(&look.color);
        match mode {
            Customize::BodyHair => {
                if let Some(v) = name.and_then(|name| self.value(name, "")) {
                    wanted.params[0] = v
                }
            }
            Customize::Skin => {
                if let Some(v) = self.value("face", "beard") {
                    wanted.params[0] = v
                }
                self.skin(slots, wanted);
            }
            Customize::FaceGen | Customize::HairTint | Customize::EyeTint => {}
            _ => {
                if let Some(v) = look.root_black {
                    wanted.color[3] = v
                }
                if let Some(v) = look.white_density {
                    wanted.params[0] = v
                }
            }
        }
        if let Some(v) = look.shininess.filter(|_| mode == Customize::Hair && wanted.extra_b[0] >= 0.) {
            wanted.extra_b[0] = v
        }
    }

    fn skin(&self, slots: &ResolvedSlots, wanted: &mut CustomizeValues) {
        if let Some(recipe) = slots.makeup.as_ref() {
            let count = wanted.makeup.count as usize;
            for (layer, field) in wanted.makeup.layers.iter_mut().zip(&recipe.fields).take(count) {
                let Some(field) = field else { continue };
                let Some(amount) = self.value(field, "") else { continue };
                if let Some(color) = self.rgb(field, "color") {
                    layer[..3].copy_from_slice(&color)
                }
                layer[3] = amount;
            }
        }
        if slots.decal.is_some() && self.decal().is_some() {
            if let Some(color) = self.rgb("decal", "color") {
                wanted.extra_a[..3].copy_from_slice(&color)
            }
            if let Some(scale) = self.value("decal", "scale") {
                wanted.extra_a[3] = scale
            }
            for (i, field) in ["posX", "posY", "angle"].iter().enumerate() {
                if let Some(v) = self.value("decal", field) {
                    wanted.extra_b[i] = v
                }
            }
            if let Some(mirror) = self.value("decal", "mirror") {
                wanted.extra_b[3] = if mirror > 0.5 { -1. } else { 1. }
            }
        }
        if let Some(v) = self.value("burn", "scar").filter(|_| slots.burn.is_some()) {
            wanted.extra_b[1] = v
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn older_and_newer_field_names_are_resolved_in_order() {
        let mut colors = Colors::default();
        for (field, value) in [
            ("HairColor_R", 1.),
            ("hair_color_R", 0.3),
            ("hair_Color_g", 0.1),
            ("HAIR_color_b", 0.2),
            ("hairshininess", 0.7),
            ("eyeR_IrisColor_R", 0.5),
        ] {
            colors.0.insert(field.to_ascii_lowercase(), (0, value));
        }
        let hair = colors.look("Hair").unwrap();
        assert_eq!(hair.color, [0.3, 0.1, 0.2]);
        assert_eq!(hair.shininess, Some(0.7));
        let mut values = CustomizeValues {
            color: [1.; 4],
            params: [0.; 4],
            extra_a: [0.; 4],
            extra_b: [0.; 4],
            makeup: Default::default(),
        };
        colors.eye("P[FG_A_1500]_eye_Left", &mut values);
        assert_eq!(values.params, [0.; 4]);
        colors.eye("P[FG_A_1500]_eye_Right", &mut values);
        assert_eq!(values.params, [0.5, 128. / 255., 128. / 255., 0.]);
        assert_eq!(values.color, [1.; 4]);
    }
}
