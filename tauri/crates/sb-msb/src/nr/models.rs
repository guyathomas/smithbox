//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, NoData};

sections! { type_data }

entries! {
    Models "MODEL_PARAM_ST" version 78, names Utf16 unique,
    kind |r| u32 at 8;
    label |v| format!("{} {}", v.kind().name, v.name);

    /// A model file available for parts to reference.
    pub struct Model as "SoulsFormats.MSB_NR+Model" {
        /// A path to a .sib file, presumed to be some kind of editor placeholder.
        sib_path "SibPath": String = String::new(),
        unk1c "Unk1C": i32 = 0,
        /// The name of this entry.
        name "Name": String = String::from("mXXXXXX"),
    }

    pub enum ModelData {
        /// A model for fixed terrain or scenery.
        MapPiece(NoData) = 0, "MapPieces", "mXXXXXX";
        /// A model for a non-player entity.
        Enemy(NoData) = 2, "Enemies", "cXXXX";
        /// A model for a player spawn point?
        Player(NoData) = 4, "Players", "c0000";
        /// A model for collision physics.
        Collision(NoData) = 5, "Collisions", "hXXXXXX";
        /// An character model with an unknown unique element
        UniqueCharacter(NoData) = 8, "UniqueCharacters", "cXXXX";
        /// An asset model with an unknown unique element
        UniqueAsset(NoData) = 9, "UniqueAssets", "AEGxxx_xxx";
        /// A model for a dynamic prop. ER successor to obj
        Asset(NoData) = 10, "Assets", "AEGxxx_xxx";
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
