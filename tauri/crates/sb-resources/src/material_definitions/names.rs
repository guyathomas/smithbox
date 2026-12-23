//! What the names of shaders and textures say.

use super::values::parse_digits;

/// The file name of a shader's path without its extension. The paths are those of a Windows network, whatever this
/// runs on.
pub fn file_stem(path: &str) -> &str {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

/// The bracketed parts of a shader's name: `AMSN_V`, `Mb2` and `Ov_N` of `M[AMSN_V][Mb2][Ov_N]`.
pub(super) fn tokens(shader: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut rest = shader;
    while let Some((_, after)) = rest.split_once('[') {
        rest = after;
        if let Some((token, after)) = after.split_once(']').filter(|(token, _)| !token.is_empty()) {
            tokens.push(token.to_owned());
            rest = after;
        }
    }
    tokens
}

/// The number of layers an `Mb2` to `Mb9` stands for.
pub(super) fn layers_of(token: &str) -> Option<i32> {
    match token.strip_prefix("Mb")?.as_bytes().first()? {
        digit @ b'2'..=b'9' => Some(i32::from(digit - b'0')),
        _ => None,
    }
}

/// Strips the shader from a param's name: `M_Flag__Mb2__snp_0_float_20` is `snp_0_float_20`.
pub fn short_param(name: &str) -> &str {
    name.find("snp_").map_or(name, |start| &name[start..])
}

/// The slot in a sampler's type, and what follows it: 7 and `AlbedoMap_0` for `C_AMSN__snp_Texture2D_7_AlbedoMap_0`.
pub fn texture_slot(name: &str) -> Option<(i32, &str)> {
    const SLOT: &str = "Texture2D_";
    name.match_indices(SLOT).find_map(|(at, _)| {
        let (slot, rest) = name[at + SLOT.len()..].split_once('_')?;
        Some((parse_digits(slot)?, rest))
    })
}

/// DES's and DS1's "Col" shaders (`DS_Phn_ColDifSpcBmp`, `FRPG_Foliage_ColDif`): the Col is the vertex color, which
/// multiplies the diffuse. Their water, ghost and snow shaders don't have it.
pub(super) fn has_vertex_color(shader: &str) -> bool {
    let letters = shader.strip_prefix("DS_").or_else(|| shader.strip_prefix("FRPG_"));
    let after = letters.and_then(|name| {
        let after = name.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        after.strip_prefix("_Col").filter(|_| after.len() < name.len())
    });
    after.is_some_and(|after| after.chars().next().is_none_or(|c| c.is_ascii_uppercase()))
}

/// Sky and clouds.
pub(super) fn is_sky(shader: &str) -> bool {
    const SKIES: [&str; 6] = ["Sky", "Clouds", "DistantClouds", "Atmosphere", "BurningSky", "Sea_of_Clouds"];
    shader.strip_prefix("M[").is_some_and(|name| starts_with_any(name, &SKIES))
}

pub(super) fn is_flame(shader: &str) -> bool {
    let name = shader.strip_prefix("M[").map(|name| name.strip_prefix("m11_05_WorldTree][").unwrap_or(name));
    name.is_some_and(|name| name.starts_with("Flame"))
}

pub(super) fn is_water(shader: &str) -> bool {
    is_metallic_water(shader) || shader.starts_with("GXFlver_Water") || is_sekiro_water(shader)
}

/// The water of Elden Ring and later.
fn is_metallic_water(shader: &str) -> bool {
    const WATERS: [&str; 12] = [
        "PlacidLake",
        "Lake",
        "Sea]",
        "MuddyWater",
        "PoisonSwamp",
        "CurseSwamp2",
        "MossSwamp",
        "Swamp]",
        "SkyWater",
        "Oil_Liquid",
        "Ocean_ExtraBoss",
        "CrystalLiquid",
    ];
    let name = shader.strip_prefix("M[").map(|name| {
        let cutscene = name.strip_prefix("Cutscene][").or_else(|| name.strip_prefix("CutScene]["));
        cutscene.unwrap_or(name)
    });
    name.is_some_and(|name| {
        starts_with_any(name, &WATERS) || name.strip_prefix("Water").is_some_and(|rest| !rest.starts_with("Fall_Foam"))
    })
}

/// `M[Interaction]_Water`, `M[Flow]_Tessellation_PoisonWater` and so on, but not the foams and waterfalls. Their
/// textures are normals, a flow map and masks, with no albedo, so as an ordinary surface they were a flat gray.
fn is_sekiro_water(shader: &str) -> bool {
    let kind = shader.strip_prefix("M[Interaction]_").or_else(|| shader.strip_prefix("M[Flow]_"));
    kind.is_some_and(|kind| matches!(kind.strip_prefix("Tessellation_").unwrap_or(kind), "Water" | "PoisonWater"))
}

/// The MulMask and DirtMask shaders of Bloodborne and DS3.
pub(super) fn is_mask_blend(shader: &str) -> bool {
    shader.strip_prefix("GXFlver_").is_some_and(|name| name.contains("MulMask") || name.contains("DirtMask"))
}

/// `GXFlver_ColDifSpcBumpIbl_Bloody_Df`, `..._Df_Cloth`, `..._Df_Cm`.
pub(super) fn is_double_face(shader: &str) -> bool {
    shader.strip_prefix("GXFlver_").is_some_and(|name| {
        name.match_indices("_Df").any(|(at, found)| matches!(name.as_bytes().get(at + found.len()), None | Some(b'_')))
    })
}

/// A normal map: MATBIN's `NormalMap`, or an MTD's `g_BumpmapTexture` and `g_BumpmapTexture2`. Not
/// `g_DetailBumpmapTexture`, which is an overlay.
pub(super) fn is_normal_role(role: &str) -> bool {
    role == NORMAL || starts_with_ignore_case(role, "g_Bumpmap")
}

/// An albedo: MATBIN's `AlbedoMap`, or an MTD's `g_DiffuseTexture` and `g_DiffuseTexture2`.
pub(super) fn is_albedo_role(role: &str) -> bool {
    role == ALBEDO || starts_with_ignore_case(role, "g_Diffuse")
}

pub(super) const ALBEDO: &str = "AlbedoMap";
pub(super) const NORMAL: &str = "NormalMap";
pub(super) const METALLIC: &str = "MetallicMap";
pub(super) const EMISSIVE: &str = "EmissiveMap";

fn starts_with_any(text: &str, starts: &[&str]) -> bool {
    starts.iter().any(|start| text.starts_with(start))
}

pub(super) fn starts_with_ignore_case(text: &str, start: &str) -> bool {
    text.as_bytes().get(..start.len()).is_some_and(|text| text.eq_ignore_ascii_case(start.as_bytes()))
}

pub(super) fn contains_ignore_case(text: &str, part: &str) -> bool {
    text.as_bytes().windows(part.len()).any(|text| text.eq_ignore_ascii_case(part.as_bytes()))
}
