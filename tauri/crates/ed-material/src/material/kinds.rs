use sb_assets::mtd::BlendMode;

use super::{find_name, same_name, short_name, EntryList, Material, Value};

/// What kinds of material one is, for the filter of the file list. It can be several at once: each has a bit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MaterialKinds(pub u32);

impl MaterialKinds {
    pub const ALBEDO_ONLY: Self = Self(1 << 0);
    pub const METALLIC: Self = Self(1 << 1);
    pub const EMISSIVE: Self = Self(1 << 2);
    pub const SCROLLING: Self = Self(1 << 3);
    pub const TRANSPARENT: Self = Self(1 << 4);
    pub const CUTOUT: Self = Self(1 << 5);
    pub const LAYERED: Self = Self(1 << 6);
    pub const OVERLAY: Self = Self(1 << 7);
    pub const UNLIT: Self = Self(1 << 8);
    pub const FUR_HAIR: Self = Self(1 << 9);
    pub const WATER: Self = Self(1 << 10);
    pub const SNOW: Self = Self(1 << 11);

    /// In the order of the filter, with the names that their texts have: `MAT_Kind_<name>` and `MAT_Kind_<name>_TT`.
    pub const ALL: [(Self, &'static str); 12] = [
        (Self::ALBEDO_ONLY, "AlbedoOnly"),
        (Self::METALLIC, "Metallic"),
        (Self::EMISSIVE, "Emissive"),
        (Self::SCROLLING, "Scrolling"),
        (Self::TRANSPARENT, "Transparent"),
        (Self::CUTOUT, "Cutout"),
        (Self::LAYERED, "Layered"),
        (Self::OVERLAY, "Overlay"),
        (Self::UNLIT, "Unlit"),
        (Self::FUR_HAIR, "FurHair"),
        (Self::WATER, "Water"),
        (Self::SNOW, "Snow"),
    ];

    /// Whether it is one of `wanted`.
    pub fn intersects(self, wanted: Self) -> bool {
        self.0 & wanted.0 != 0
    }

    /// Whether it is all of `wanted`, and perhaps others.
    pub fn has_all(self, wanted: Self) -> bool {
        self.0 & wanted.0 == wanted.0
    }

    /// The kinds with these names. Others are left out.
    pub fn named(names: &[String]) -> Self {
        let named = Self::ALL.iter().filter(|(_, name)| names.iter().any(|other| other == name));
        Self(named.fold(0, |all, (kind, _)| all | kind.0))
    }

    pub fn names(self) -> Vec<String> {
        let own = Self::ALL.iter().filter(|(kind, _)| self.intersects(*kind));
        own.map(|(_, name)| (*name).to_owned()).collect()
    }

    /// Looks at the name of the file and of its shader, which both have the marks of FromSoftware (`M[AMSN_V][Mb2]`,
    /// `P[ARSN]_e`), at the types of the textures and at the params. The rules are the same for all games: one only
    /// finds something where a game has such a field (`MaterialKinds.Classify`).
    pub fn of(path: &str, material: &Material) -> Self {
        let names = format!("{} {}", short_name(path), short_name(material.shader_path()));
        let marks: Vec<_> = marks(&names).collect();
        let words: Vec<_> = names.split(['_', '[', ']', ' ', '-', '.']).filter(|word| !word.is_empty()).collect();
        let textures: Vec<_> = material.list(material.texture_list()).map(|texture| texture.name()).collect();
        let params: Vec<_> = material
            .list(EntryList::Params)
            .map(|param| (param.name(), param.value().unwrap_or(Value::None)))
            .collect();
        let blend_mode = params.iter().find_map(|(name, value)| match value {
            Value::Ints(values) if values.len() == 1 && name.ends_with("g_BlendMode") => Some(values[0]),
            _ => None,
        });

        let has = |text: &str, part: &str| find_name(text, part).is_some();
        let has_texture = |part: &str| textures.iter().any(|ty| has(ty, part));
        let has_word = |word: &str| words.iter().any(|other| same_name(other, word));
        let is_mode = |modes: &[BlendMode]| blend_mode.is_some_and(|mode| modes.iter().any(|m| *m as i32 == mode));
        let albedos = textures.iter().filter(|ty| has(ty, "Albedo") || has(ty, "Diffuse")).count();

        let mut kinds = Self::default();
        let mut add = |kind: Self, is_kind: bool| kinds.0 |= if is_kind { kind.0 } else { 0 };
        // [A] in the newer games and [D] in Dark Souls
        let is_albedo = marks.iter().any(|mark| same_name(mark, "A") || same_name(mark, "D"));
        add(Self::ALBEDO_ONLY, is_albedo || !textures.is_empty() && albedos == textures.len());
        add(Self::METALLIC, has_texture("Metallic"));
        add(
            Self::EMISSIVE,
            has(&names, "Emissive")
                || has(&names, "Glow")
                || has_suffix(&names, "em", false)
                || has_texture("Emissive")
                || params.iter().any(|(name, _)| has(name, "Emissive")),
        );
        let scrolls = params.iter().any(|(name, value)| has(name, "Scroll") && !is_zero(value));
        add(Self::SCROLLING, has(&names, "Scroll") || scrolls);
        let is_opaque = [BlendMode::Normal, BlendMode::TexEdge, BlendMode::LSNormal, BlendMode::LSTexEdge];
        add(
            Self::TRANSPARENT,
            blend_mode.is_some() && !is_mode(&is_opaque)
                || has_word("Alp")
                || has_word("Alpha")
                || words.iter().any(|word| has(word, "Transparen") || has(word, "Translucen")),
        );
        let is_edge = is_mode(&[BlendMode::TexEdge, BlendMode::LSTexEdge]);
        add(Self::CUTOUT, is_edge || has_suffix(&names, "e", false) || has_word("Edge"));
        let is_blend = |mark: &str| {
            let is_layer = |rest: &str| rest.starts_with(|c: char| c.is_ascii_digit());
            starts_with(mark, "Mb").is_some_and(is_layer) || has(mark, "Multiple") || has(mark, "DetailBlend")
        };
        let is_layered = marks.iter().any(|mark| is_blend(mark)) || has_suffix(&names, "m", true);
        add(Self::LAYERED, is_layered || albedos > 1);
        let is_overlay = marks.iter().any(|mark| starts_with(mark, "Ov").is_some());
        add(Self::OVERLAY, is_overlay || has_texture("Detail"));
        add(Self::UNLIT, has(&names, "NoLight"));
        let is_hairy = words.iter().any(|word| starts_with(word, "Fur").is_some() || has(word, "Hair"));
        add(Self::FUR_HAIR, is_hairy);
        let is_water = is_mode(&[BlendMode::Water, BlendMode::WaterWave, BlendMode::LSWater]);
        add(Self::WATER, is_water || has(&names, "Water") || has(&names, "Ocean"));
        add(Self::SNOW, has(&names, "Snow"));
        kinds
    }
}

/// What is between brackets: `AMSN_V` and `Mb2`.
fn marks(names: &str) -> impl Iterator<Item = &str> {
    let mut rest = names;
    std::iter::from_fn(move || {
        let (_, after) = rest.split_once('[')?;
        let (mark, after) = after.split_once(']')?;
        rest = after;
        Some(mark)
    })
}

/// The rest of a text that begins with this, in any case.
fn starts_with<'a>(text: &'a str, start: &str) -> Option<&'a str> {
    text.get(..start.len()).filter(|part| part.eq_ignore_ascii_case(start)).map(|part| &text[part.len()..])
}

/// Whether a name ends with `_` and this, as those of the older games do: `_2m`, `_e`, `_em`.
fn has_suffix(names: &str, suffix: &str, may_have_digit: bool) -> bool {
    names.match_indices('_').any(|(at, _)| {
        let rest = &names[at + 1..];
        let rest = rest.strip_prefix(|c: char| may_have_digit && c.is_ascii_digit()).unwrap_or(rest);
        starts_with(rest, suffix)
            .is_some_and(|rest| rest.chars().next().is_none_or(|c| matches!(c, '_' | '[') || c.is_whitespace()))
    })
}

fn is_zero(value: &Value) -> bool {
    match value {
        Value::None => true,
        Value::Bool(value) => !value,
        Value::Ints(values) => values.iter().all(|value| *value == 0),
        Value::Floats(values) => values.iter().all(|value| *value == 0.0),
    }
}
