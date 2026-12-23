//! The collision materials that a compressed mesh stores for its groups of triangles (`HavokCollisionMaterials`), and
//! how a FLVER's materials name them.
//!
//! The names are those of the OBJ2HKX exporter: a material called `hkm_<name>_<property>`, such as
//! `hkm_Cobblestone_Safe1`, has the ID of its name plus that of its property. The property can be left out. ER's map
//! collision uses the same IDs (429 is Without and Slide1).

/// The surfaces.
pub const NAMES: [(&str, u32); 32] = [
    ("Dummy", 0),
    ("Cobblestone", 1),
    ("Stone", 2),
    ("Soil", 3),
    ("Wood", 4),
    ("Grassland", 5),
    ("Gravel", 6),
    ("Missing", 7),
    ("Trees", 8),
    ("Swamp", 9),
    ("Nest", 10),
    ("Iron", 11),
    ("Flesh", 12),
    ("Sand", 13),
    ("Bones", 14),
    ("Ash", 15),
    ("RoofTiles", 16),
    ("Cloth", 17),
    ("FallenLeaves", 18),
    ("Bell", 19),
    ("WaterPuddle", 20),
    ("WaterAnkles", 21),
    ("WaterKnees", 22),
    ("PoisonSwampShallow", 23),
    ("PoisonSwampDeep", 24),
    ("PoisonSwampKnees", 25),
    ("PoisonSwampPuddle", 26),
    ("WaterWaist", 27),
    ("Carpet", 28),
    ("Without", 29),
    ("Eclipse", 30),
    ("GodGraveNet", 31),
];

/// What a surface can have besides, added to its ID.
pub const PROPERTIES: [(&str, u32); 5] =
    [("Safe1", 100), ("Safe2", 200), ("Safe3", 300), ("Slide1", 400), ("Slide2", 500)];

/// The collision material that a FLVER material's name (`hkm_<name>` or `hkm_<name>_<property>`) gives, or `None` if it
/// gives none. Case doesn't matter, and nor does what follows another underscore.
pub fn parse(material_name: &str) -> Option<u32> {
    let find = |list: &[(&str, u32)], name: &str| {
        list.iter().find(|(known, _)| known.eq_ignore_ascii_case(name)).map(|&(_, id)| id)
    };
    let (prefix, rest) = material_name.split_at_checked(4)?;
    if !prefix.eq_ignore_ascii_case("hkm_") {
        return None;
    }
    let mut parts = rest.split('_');
    let name = find(&NAMES, parts.next()?)?;
    Some(name + parts.next().map_or(Some(0), |property| find(&PROPERTIES, property))?)
}
