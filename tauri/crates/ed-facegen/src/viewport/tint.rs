//! FaceGen operates on private instances of the materials. Rebuild each
//! set of colours from the authored values, never from the previous edit.
use std::sync::Arc;

use ed_preview::composition::{FacePart, SHARED_HEAD};
use sb_project::locators::models;
use sb_render::{
    flver_materials::{customize_mode, LoadedMaterial, MaterialTexture as Slot},
    resources::{Handle, Kind, Kinds, Load, LoadOptions, Pool},
    textures::TextureResource,
};
use sb_resources::material_definitions::Customize;

use super::{
    colors::{Colors, Look},
    shape::Part,
};

pub struct Tint {
    materials: Vec<Entry>,
    pub needs_face: bool,
    pub needs_decal: bool,
}
struct Entry {
    material: Arc<LoadedMaterial>,
    color: Option<String>,
    mode: Customize,
    face: bool,
}

fn part_color(field: &str) -> Option<&str> {
    let lower = field.to_ascii_lowercase();
    ["_partsid", "partsid", "style"]
        .into_iter()
        .find(|suffix| lower.ends_with(suffix))
        .map(|suffix| &field[..field.len() - suffix.len()])
}

fn female_skin(pool: &Pool, material: &LoadedMaterial, place: Slot) {
    let Some(own) = material.texture(place) else { return };
    let name = own.name().to_ascii_lowercase();
    let Some(i) = name.find("_m_") else { return };
    let female = pool.find::<TextureResource>(&format!("{}_f_{}", &name[..i], &name[i + 3..]));
    if female.is_loaded() {
        material.set_texture(place, Some(female))
    }
}

impl Tint {
    pub fn new(pool: &Pool, parts: &[Part<'_>], fields: &[FacePart]) -> Self {
        let female = parts.iter().any(|p| p.name.to_ascii_lowercase().starts_with("fc_f_"))
            && parts.iter().any(|p| p.name.eq_ignore_ascii_case(SHARED_HEAD));
        let mut tint = Tint { materials: Vec::new(), needs_face: false, needs_decal: false };
        for part in parts {
            let own_color = fields
                .iter()
                .find(|field| field.model.as_deref().is_some_and(|name| name.eq_ignore_ascii_case(part.name)))
                .and_then(|field| part_color(&field.field));
            for material in &part.model.materials {
                let Some(definition) = material.material().definition.as_deref() else { continue };
                let Some(slots) = definition.slots.as_ref() else { continue };
                let Some(wants) = slots.character_color.as_deref() else { continue };
                let mode = customize_mode(Some(definition));
                let face = mode == Customize::FaceGen && slots.body_type.is_some();
                if face && female {
                    female_skin(pool, material, Slot::CustomizeSecond);
                    female_skin(pool, material, Slot::Normal(0));
                }
                tint.needs_face |= face;
                tint.needs_decal |= mode == Customize::Skin && slots.decal.is_some();
                let color = if wants.eq_ignore_ascii_case("part") { own_color } else { Some(wants) };
                tint.materials.push(Entry { material: material.clone(), color: color.map(str::to_owned), mode, face });
            }
        }
        tint
    }

    pub fn apply(&self, colors: &Colors, face: Option<u16>, decal: Option<Handle<TextureResource>>) {
        for entry in &self.materials {
            let material = &entry.material;
            let own = material.material();
            let Some(slots) = own.definition.as_ref().and_then(|d| d.slots.as_ref()) else { continue };
            let name = entry.color.as_deref();
            let look = name.and_then(|name| colors.look(name));
            if let Some(mut wanted) = own.customize.clone() {
                if entry.mode == Customize::Eye {
                    colors.eye(&format!("{} {}", own.name, own.own_name.as_deref().unwrap_or_default()), &mut wanted);
                } else {
                    let look = look.or_else(|| {
                        entry.face.then(|| Look::plain([wanted.color[0], wanted.color[1], wanted.color[2]]))
                    });
                    if let Some(look) = &look {
                        colors.customize(slots, entry.mode, name, look, &mut wanted)
                    }
                    if entry.face {
                        if let Some(index) = face {
                            material.set_drawn_texture(Slot::Face, index)
                        } else {
                            material.set_texture(Slot::Face, None)
                        }
                    }
                    if entry.mode == Customize::Skin && slots.decal.is_some() {
                        material.set_texture(Slot::Decal, look.and(decal.clone()));
                    }
                }
                if material.customize().as_ref() != Some(&wanted) {
                    material.set_customize(wanted)
                }
            } else {
                let mut diffuse = own.diffuse;
                if let Some(look) = look {
                    if let Some(base) = slots.color.filter(|_| own.albedo_from_color()) {
                        for ((out, base), value) in diffuse.iter_mut().zip(base).zip(look.color) {
                            *out *= if base > 1e-4 { value / base } else { value }
                        }
                    } else if slots.customize == Customize::None {
                        for (out, value) in diffuse.iter_mut().zip(look.color) {
                            *out *= value;
                        }
                    }
                }
                material.set_diffuse(diffuse)
            }
        }
    }
}

pub fn decal(pool: &Pool, part: &str) -> (Handle<TextureResource>, Load) {
    let texture = pool.find(&format!("{part}_n"));
    let options = LoadOptions { kinds: Kinds::of(Kind::Texture), ..Default::default() };
    let asset = models::part(pool.project(), part);
    let load = pool.load_asset::<TextureResource>(&asset, &options);
    (texture, load)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn part_fields() {
        assert_eq!(part_color("hair_PartsId"), Some("hair"));
        assert_eq!(part_color("beardPartsID"), Some("beard"));
        assert_eq!(part_color("HairStyle"), Some("Hair"));
        assert_eq!(part_color("HairColor"), None);
    }
}
