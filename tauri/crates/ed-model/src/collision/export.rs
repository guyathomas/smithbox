//! Collision material names used by the model exporter's ColMatConfig.
//! Export labels are independent of the game's editable HitMtrlParam rows
//! and of the hkm_ naming convention used to create a compressed mesh.
use sb_contract::ProjectType;
use sb_hkgeom::builders::materials::{NAMES, PROPERTIES};

const ELDEN_RING: [&str; 50] = [
    "None",
    "Stock",
    "Rock",
    "Sand",
    "Wood",
    "Dirt",
    "Ore",
    "Lava",
    "ScarletTree",
    "9",
    "10",
    "IronGrate",
    "ScarletMushroom",
    "13",
    "Bone",
    "15",
    "16",
    "17",
    "18",
    "19",
    "20",
    "Water",
    "22",
    "ShallowPoisonSwamp",
    "PoisonSwamp",
    "25",
    "26",
    "27",
    "28",
    "29",
    "30",
    "31",
    "32",
    "33",
    "34",
    "35",
    "36",
    "37",
    "38",
    "39",
    "40",
    "41",
    "42",
    "43",
    "RainDirt",
    "45",
    "ScarletSwamp",
    "47",
    "48",
    "LakeofRot",
];

/// The names stored in the DS3/ER material tables for one combined ID.
/// An unknown surface or property stays unknown.
pub fn material(game: ProjectType, id: u32) -> Option<(&'static str, Option<&'static str>)> {
    let surface = id % 100;
    let name = match game {
        ProjectType::DS3 => NAMES.iter().find(|(_, candidate)| *candidate == surface)?.0,
        ProjectType::ER => *ELDEN_RING.get(surface as usize)?,
        _ => return None,
    };
    let property = id - surface;
    let modifier =
        if property == 0 { None } else { Some(PROPERTIES.iter().find(|(_, candidate)| *candidate == property)?.0) };
    Some((name, modifier))
}

#[test]
fn property_and_surface_are_game_specific() {
    use sb_contract::ProjectType::{DS3, ER};
    assert_eq!(material(DS3, 101), Some(("Cobblestone", Some("Safe1"))));
    assert_eq!(material(ER, 101), Some(("Stock", Some("Safe1"))));
    assert_eq!(material(ER, 449), Some(("LakeofRot", Some("Slide1"))));
    assert_eq!(material(DS3, 449), None);
    assert_eq!(material(ER, 621), None);
    assert_eq!(material(ER, 21), Some(("Water", None)));
}
