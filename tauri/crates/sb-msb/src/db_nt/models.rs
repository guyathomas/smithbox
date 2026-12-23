//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, structs, NoData};

sections! { type_data }

entries! {
    Models "MODEL_PARAM_ST" version 66, names Utf16 unique,
    kind |r| u32 at 8;
    label |v| format!("{} {}", v.kind().name, v.name);

    pub struct Model as "SoulsFormats.MSB_DB_NT+Model" {
        sib_path "SibPath": String = String::new(),
        unk1c "Unk1C": i32 = 0,
        name "Name": String = String::from("mXXXXXX"),
    }

    pub enum ModelData {
        MapPiece(MapPiece) = 0, "MapPieces", "mXXXXXX";
        Enemy(NoData) = 2, "Enemies", "cXXXX";
        Player(NoData) = 4, "Players", "c0000";
        Collision(NoData) = 5, "Collisions", "hXXXXXX";
        DummyEnemy(NoData) = 8, "DummyEnemies", "cXXXX";
        DummyAsset(NoData) = 9, "DummyAssets", "AEGxxx_xxx";
        Asset(NoData) = 10, "Assets", "AEGxxx_xxx";
        PrefabAsset(NoData) = 11, "PrefabAssets", "AEGxxx_xxx";
    }
}

layout! {
    Model {
        offset(name), kind(u32), id(i32), offset(sib), instances(i32), fields(unk1c), offset(type_data: type_data),
        at(name) {
            name(utf16),
        },
        at(sib) {
            text(utf16, sib_path), align(8),
        },
        at(type_data: type_data) {
            section(type_data),
        },
    }
}

structs! {
    pub struct MapPiece as "SoulsFormats.MSB_DB_NT+Model+MapPiece" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
    }
}

layout! {
    MapPiece in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c),
        }
    }
}
