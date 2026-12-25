//! Which object or model a row is about (`ParamMapReferences`).

use sb_contract::ProjectType;

/// An object of a map by its entity ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapObject {
    pub map: String,
    /// 0 when only the map is known.
    pub entity_id: u32,
    /// The key of the text that says what it is.
    pub tip: &'static str,
}

/// The treasure of a map that gives an item lot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemLot {
    pub map: String,
    /// The lot that the treasure names. For a lot of New Game Plus that is the one of the first journey.
    pub lot: i32,
}

/// Two digits of an ID.
fn pair(digits: &str, at: usize) -> Option<&str> {
    digits.get(at..at + 2)
}

/// `m30_10_00_00` from the first four digits.
fn block_of(digits: &str) -> Option<String> {
    Some(format!("m{}_{}_00_00", pair(digits, 0)?, pair(digits, 2)?))
}

/// The tile of Elden Ring's world that ten digits begin with. The two worlds have 10 and 20 there for 60 and 61.
fn tile_of(digits: &str) -> Option<String> {
    let area = match pair(digits, 0)? {
        "10" => "60",
        "20" => "61",
        area => area,
    };
    Some(format!("m{area}_{}_{}_00", pair(digits, 2)?, pair(digits, 4)?))
}

/// The map of a legacy dungeon that eight digits begin with.
fn dungeon_of(digits: &str) -> Option<String> {
    Some(format!("m{}_{}_{}0_00", pair(digits, 0)?, pair(digits, 2)?, digits.get(4..5)?))
}

/// The object that a row is for: a bonfire, a lamp, a boss or a buddy stone. `number` gives the value of a field. Whether the
/// project has the map isn't looked at.
pub fn object_of(game: ProjectType, param: &str, row: i32, number: impl Fn(&str) -> Option<i64>) -> Option<MapObject> {
    use ProjectType::{BB, DS1, DS1R, DS3, ER, SDT};
    let tile = |fields: [&str; 3]| {
        let [area, block, region] = fields.map(&number);
        Some(format!("m{:02}_{:02}_{:02}_00", area?, block?, region?))
    };
    let (map, entity_id, tip) = match param {
        "BonfireWarpParam" if matches!(game, ER | DS3 | SDT) => {
            // The enemy is 1000 before the bonfire's object
            let id = (number("bonfireEntityId")? as u32).wrapping_sub(1000);
            let map = if game == ER { tile(["areaNo", "gridXNo", "gridZNo"])? } else { block_of(&id.to_string())? };
            (map, id, "PARAM_MapRef_Action_View_In_Map_Bonfire_TT")
        }
        "ReturnPointParam" if game == BB => {
            let id = (number("returnPointEntityId")? as u32).wrapping_sub(2000);
            let map = format!("m{:02}_{:02}_00_00", number("areaNo")?, number("blockNo")?);
            (map, id, "PARAM_MapRef_Action_View_In_Map_Lamp_TT")
        }
        "GameAreaParam" => {
            let digits = row.to_string();
            let is_long = digits.len() == 7;
            let map = match game {
                ER => tile(["bossMapAreaNo", "bossMapBlockNo", "bossMapMapNo"])?,
                DS3 | SDT | BB if is_long => block_of(&digits)?,
                DS1 | DS1R if is_long => format!("m{}_0{}_00_00", pair(&digits, 0)?, digits.get(2..3)?),
                _ => return None,
            };
            (map, row as u32, "PARAM_MapRef_Action_View_In_Map_Boss_TT")
        }
        "BuddyStoneParam" if game == ER => {
            let digits = row.to_string();
            let map = match digits.len() {
                8 => dungeon_of(&digits)?,
                10 => tile_of(&digits)?,
                _ => return None,
            };
            (map, row as u32, "PARAM_MapRef_Action_View_In_Map_BuddyStone_TT")
        }
        _ => return None,
    };
    Some(MapObject { map, entity_id, tip })
}

/// The map whose treasure can give the item lot of a row. Whether the project has the map isn't looked at.
pub fn item_lot(game: ProjectType, param: &str, row: i32) -> Option<ItemLot> {
    use ProjectType::{AC6, BB, DS1, DS1R, DS3, ER, NR, SDT};
    let wanted = if matches!(game, ER | NR) { "ItemLotParam_map" } else { "ItemLotParam" };
    if param != wanted || row < 0 {
        return None;
    }
    let digits = row.to_string();
    // The lots of the maps `XX_01` have a 10 there
    let block = |digits: &str| {
        let block = match pair(digits, 2)? {
            "10" => "01",
            block => block,
        };
        Some(format!("m{}_{block}_00_00", pair(digits, 0)?))
    };
    let (map, lot) = match (game, digits.len()) {
        (DS1 | DS1R | SDT, 7..) | (BB | DS3, 7) => (block(&digits)?, row),
        // New Game Plus: 20 before the lot of the first journey
        (BB | DS3, 9) => (block(&digits[2..])?, row - 200_000_000),
        (ER | NR, 8) => (dungeon_of(&digits)?, row),
        (ER | NR, 9..) => (tile_of(&digits)?, row),
        (AC6, 10..) => (format!("m01_{}_{}_00", pair(&digits, 2)?, pair(&digits, 4)?), row),
        _ => return None,
    };
    Some(ItemLot { map, lot })
}

/// The asset of a row of `AssetEnvironmentGeometryParam`: `AEG099_060` for 99060.
pub fn asset_name(row: i32) -> Option<String> {
    (0..1_000_000).contains(&row).then(|| format!("AEG{:03}_{:03}", row / 1000, row % 1000))
}

/// The model that a bullet leaves where it hits.
pub fn bullet_model(game: ProjectType, asset: i32) -> Option<String> {
    match game {
        _ if asset <= 0 => None,
        ProjectType::DS3 => (asset < 1_000_000).then(|| format!("o{asset:06}")),
        _ => asset_name(asset).map(|name| name.to_lowercase()),
    }
}
