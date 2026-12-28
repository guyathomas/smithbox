//! Per-map and per-area texture locations and the game's map piece names.
use sb_contract::ProjectType::{self, *};

pub(crate) fn textures(game: ProjectType) -> bool {
    matches!(game, DS1 | DS1R | BB | DS3 | SDT | DS2 | DS2S)
}

pub(super) fn per_map(game: ProjectType) -> bool {
    matches!(game, DS2 | DS2S)
}

fn digits(text: &str, n: usize) -> bool {
    text.len() == n && text.bytes().all(|b| b.is_ascii_digit())
}

pub(super) fn map_id(name: &str) -> bool {
    name.len() == 12 && name.strip_prefix(['m', 'M']).is_some_and(|p| p.split('_').all(|n| digits(n, 2)))
}

fn area(name: &str) -> bool {
    name.strip_prefix('m').is_some_and(|n| digits(n, 2))
}

pub(crate) fn key(game: ProjectType, map: &str) -> Option<String> {
    let map = map.to_ascii_lowercase();
    if per_map(game) {
        map_id(&map).then_some(map)
    } else {
        let key = map.get(..3)?;
        area(key).then(|| key.into())
    }
}

pub(crate) fn binder(game: ProjectType, path: &str) -> Option<String> {
    let path = path.replace('\\', "/").to_ascii_lowercase();
    let path = path.strip_prefix('/').unwrap_or(&path).strip_suffix(".tpfbhd")?;
    if per_map(game) {
        let id = format!("m{}", path.strip_prefix("model/map/t")?);
        map_id(&id).then_some(id)
    } else {
        let (folder, name) = path.strip_prefix("map/")?.split_once('/')?;
        let (id, number) = name.split_once('_')?;
        (area(folder) && area(id) && digits(number, 4)).then(|| id.into())
    }
}

pub(super) fn texture_key(game: ProjectType, path: &str) -> Option<String> {
    let path = path.replace('\\', "/").to_ascii_lowercase();
    let id = path
        .match_indices("/map/")
        .filter_map(|(at, _)| path[at + 5..].split_once('/').map(|(s, _)| s))
        .find(|id| area(id) || map_id(id))?;
    key(game, id)
}

pub(crate) fn stem(name: &str) -> String {
    name.rsplit(['/', '\\']).next().unwrap_or_default().split('.').next().unwrap_or_default().to_lowercase()
}

pub(crate) struct Piece<'a> {
    pub number: &'a str,
    stem: &'a str,
    game: ProjectType,
}

impl<'a> Piece<'a> {
    pub fn parse(game: ProjectType, stem: &'a str) -> Option<Self> {
        if !stem.is_ascii() || !stem.starts_with(['m', 'M']) {
            return None;
        }
        let number = match game {
            DS2 | DS2S | Undefined => return None,
            DES | DS1 | DS1R => {
                if !stem.get(5..7)?.starts_with(['b', 'B']) || !digits(&stem[6..7], 1) || !digits(&stem[1..5], 4) {
                    return None;
                }
                let suffix = &stem[7..];
                if game == DES {
                    if !suffix.is_empty() {
                        return None;
                    }
                } else if !suffix.starts_with(['a', 'A']) || !digits(&suffix[1..], 2) {
                    return None;
                }
                &stem[1..5]
            }
            _ => {
                let (map, number) = stem.rsplit_once('_')?;
                if !map_id(map) || !(digits(number, 6) || digits(number, 8)) {
                    return None;
                }
                number
            }
        };
        Some(Self { stem, number, game })
    }

    /// Returns the file stem and the name that a part of the map uses.
    pub fn names(&self, map: &str, number: &str) -> Option<(String, String)> {
        if !map_id(map) || !digits(number, self.number.len()) {
            return None;
        }
        Some(match self.game {
            DES | DS1 | DS1R => {
                let model = format!("{}{number}{}", &self.stem[..1], &self.stem[5..7]);
                (if self.game == DES { model.clone() } else { format!("{model}A{}", &map[1..3]) }, model)
            }
            _ => (format!("{map}_{number}"), format!("m{number}")),
        })
    }

    pub fn suggest(&self, map: &str, mut used: impl FnMut(&str) -> bool) -> Option<String> {
        let width = self.number.len();
        let start = self.number.parse::<u32>().ok()?;
        let count = 10u32.pow(width as u32);
        for i in 0..count {
            let number = format!("{:0width$}", (start + i) % count);
            if !used(&self.names(map, &number)?.0) {
                return Some(number);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn texture_profiles_leave_out_lightmaps_and_low_binders() {
        assert_eq!(binder(DS3, "/map/m11/m11_0003.tpfbhd").as_deref(), Some("m11"));
        assert_eq!(binder(DS2S, r"\MODEL\Map\T11_00_01_02.tpfbhd").as_deref(), Some("m11_00_01_02"));
        assert_eq!(binder(DS2, "model/map/t11_00_01_02_low.tpfbhd"), None);
        assert_eq!(binder(BB, "map/m11/gi_env_m11.tpfbhd"), None);
        assert_eq!(texture_key(DS2, "N:/map/m11/test.tif"), None);
        assert_eq!(texture_key(DS3, "N:/MAP/M11_00_01_02/test.tif").as_deref(), Some("m11"));
        assert!(!map_id("m11_22_33_٤"));
    }
    #[test]
    fn suggests_unoccupied_stems_and_preserves_number_width() {
        let map = "m12_00_00_00";
        let piece = Piece::parse(DS1R, "m9999B2A10").unwrap();
        let next = piece.suggest(map, |s| s == "m9999B2A12" || s == "m0000B2A12").unwrap();
        assert_eq!(piece.names(map, &next).unwrap(), ("m0001B2A12".into(), "m0001B2".into()));
        let piece = Piece::parse(ER, "m10_00_00_00_00000003").unwrap();
        assert!(piece.names(map, "000003").is_none());
        assert_eq!(piece.names(map, piece.number).unwrap(), ("m12_00_00_00_00000003".into(), "m00000003".into()));
        assert!(Piece::parse(DS2, "m10_00_00_00_001234").is_none());
        assert!(Piece::parse(DES, "m1234b2").is_some());
    }
}
