//! How the files of map pieces and of map textures are named (`MapPiecePort.Split`, `MapTextureTransferProfile`).

use sb_contract::ProjectType;
use sb_io::encoding::to_lower_invariant;

/// The parts of a map piece's file name that a new one keeps, and its number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieceName {
    prefix: String,
    pub number: String,
    suffix: String,
}

/// Whether text has the form of a pattern, in which `#` is a digit. Case doesn't matter.
fn fits(text: &str, pattern: &str) -> bool {
    let is_like = |(c, wanted): (u8, u8)| match wanted {
        b'#' => c.is_ascii_digit(),
        _ => c.eq_ignore_ascii_case(&wanted),
    };
    text.len() == pattern.len() && text.bytes().zip(pattern.bytes()).all(is_like)
}

/// Dark Souls II has all map pieces of a map in one file, which can't get others.
pub fn can_port(game: ProjectType) -> bool {
    !matches!(game, ProjectType::DS2 | ProjectType::DS2S | ProjectType::Undefined)
}

/// `None` for a file that isn't named like a map piece of the game.
pub fn split(game: ProjectType, stem: &str) -> Option<PieceName> {
    let (is_piece, number) = match game {
        ProjectType::DS1 | ProjectType::DS1R => (fits(stem, "m####B#A##"), 1..5),
        ProjectType::DES => (fits(stem, "m####b#"), 1..5),
        _ => {
            let is_piece = fits(stem, "m##_##_##_##_######") || fits(stem, "m##_##_##_##_########");
            (is_piece, 13..stem.len())
        }
    };
    if !is_piece {
        return None;
    }
    let suffix = match game {
        ProjectType::DS1 | ProjectType::DS1R => &stem[number.end..number.end + 2],
        _ => &stem[number.end..],
    };
    Some(PieceName {
        prefix: stem[..number.start].to_owned(),
        number: stem[number].to_owned(),
        suffix: suffix.to_owned(),
    })
}

/// The name of a map piece's copy in the folder of another map.
pub fn target_stem(game: ProjectType, source: &PieceName, folder: &str, number: &str) -> String {
    let PieceName { prefix, suffix, .. } = source;
    match game {
        ProjectType::DS1 | ProjectType::DS1R => {
            format!("{prefix}{number}{suffix}A{}", folder.get(1..3).unwrap_or_default())
        }
        ProjectType::DES => format!("{prefix}{number}{suffix}"),
        _ => format!("{folder}_{number}"),
    }
}

/// How the textures of maps are found in a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapTextures {
    /// All maps share those of the assets.
    Shared,
    /// The maps of an area have binders together.
    PerArea,
    /// Dark Souls II.
    PerMap,
    /// Demon's Souls, and what isn't known.
    Unsupported,
}

impl MapTextures {
    pub fn of(game: ProjectType) -> Self {
        use ProjectType::*;
        match game {
            DS1 | DS1R | BB | DS3 | SDT => Self::PerArea,
            DS2 | DS2S => Self::PerMap,
            ER | NR | AC6 | DB | DB_NT => Self::Shared,
            _ => Self::Unsupported,
        }
    }

    pub fn has_binders(self) -> bool {
        matches!(self, Self::PerArea | Self::PerMap)
    }

    /// What the binders of a map belong to: `m10`, or in Dark Souls II the map.
    pub fn key_of_map(self, map: &str) -> Option<String> {
        let map = to_lower_invariant(map);
        if map.len() < 3 {
            return None;
        }
        if self == Self::PerMap {
            Some(map)
        } else {
            map.get(..3).map(str::to_owned)
        }
    }

    /// The same for a binder, and `None` for other files.
    pub fn key_of_binder(self, path: &str) -> Option<String> {
        let path = to_lower_invariant(&path.replace('\\', "/"));
        let path = path.strip_prefix('/').unwrap_or(&path);
        if self == Self::PerMap {
            return fits(path, "model/map/t##_##_##_##.tpfbhd").then(|| format!("m{}", &path[11..22]));
        }
        fits(path, "map/m##/m##_####.tpfbhd").then(|| path[8..11].to_owned())
    }

    /// What the path of a texture in a material says of where it is: `N:\FDP\data\Model\map\m10\tex\a.tif`.
    pub fn key_of_texture(self, path: &str) -> Option<String> {
        let parts: Vec<_> = path.split(['/', '\\']).collect();
        let is_folder = |text: &str| fits(text, "m##") || fits(text, "m##_##_##_##");
        let found = parts.windows(4).find(|part| part[1].eq_ignore_ascii_case("map") && is_folder(part[2]));
        let id = to_lower_invariant(found?[2]);
        match self {
            Self::PerMap => (id.len() == 12).then_some(id),
            _ => Some(id[..3].to_owned()),
        }
    }
}

/// What a texture is found by: the name of the file up to its first dot, in lower case.
pub fn stem(name: &str) -> String {
    let file = name.rsplit(['/', '\\']).next().unwrap_or_default();
    to_lower_invariant(file.split('.').next().unwrap_or_default())
}

/// For the order of names without case in C#, where `_` comes after the letters.
pub fn sort_key(text: &str) -> String {
    text.to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_pieces_get_names_in_the_other_map() {
        let port = |game, stem, folder| split(game, stem).map(|name| target_stem(game, &name, folder, &name.number));
        let ds3 = "m30_00_00_00_000500";
        assert_eq!(port(ProjectType::DS3, ds3, "m31_00_00_00").as_deref(), Some("m31_00_00_00_000500"));
        assert_eq!(port(ProjectType::ER, "m10_00_00_00_12345678", "m60_1").as_deref(), Some("m60_1_12345678"));
        assert_eq!(port(ProjectType::DS1R, "m2201B1A10", "m11_00_00_00").as_deref(), Some("m2201B1A11"));
        assert_eq!(port(ProjectType::DES, "m0000b0", "m03_00_00_00").as_deref(), Some("m0000b0"));
        assert_eq!(split(ProjectType::DS3, "m30_00_00_00_0005"), None);
        assert_eq!(split(ProjectType::DS1, "m2201B1"), None);
    }

    #[test]
    fn textures_say_where_they_are() {
        let area = MapTextures::PerArea;
        assert_eq!(area.key_of_map("M30_00_00_00").as_deref(), Some("m30"));
        assert_eq!(area.key_of_binder("/map/m30/M30_0001.tpfbhd").as_deref(), Some("m30"));
        assert_eq!(area.key_of_binder("/map/m30/m30_0001.tpfbdt"), None);
        assert_eq!(area.key_of_texture("N:\\FDP\\data\\Model\\map\\M31\\tex\\a.tif").as_deref(), Some("m31"));
        assert_eq!(area.key_of_texture("map\\m31\\a.tif"), None);
        let map = MapTextures::PerMap;
        assert_eq!(map.key_of_binder("/model/map/t10_02_00_00.tpfbhd").as_deref(), Some("m10_02_00_00"));
        assert_eq!(map.key_of_texture("N:/x/map/m10_02_00_00/a.tif").as_deref(), Some("m10_02_00_00"));
        assert_eq!(map.key_of_texture("N:/x/map/m10/a.tif"), None);
        assert_eq!(stem("N:\\a\\M30_Wall.tpf.dcx"), "m30_wall");
    }
}
