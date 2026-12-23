//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, NoData};

sections! {}

entries! {
    MapStudioTree "MAPSTUDIO_TREE_ST" version 0, names Utf16 none,
    kind;
    label |v| v.kind().type_name.to_string();

    pub struct Tree as "SoulsFormats.MSBD+Tree" {
        unk00 "Unk00": f32 = 0.0,
        unk04 "Unk04": f32 = 0.0,
        unk08 "Unk08": f32 = 0.0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": f32 = 0.0,
        unk14 "Unk14": f32 = 0.0,
        unk18 "Unk18": f32 = 0.0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": f32 = 0.0,
        unk24 "Unk24": f32 = 0.0,
        unk28 "Unk28": f32 = 0.0,
        unk2c "Unk2C": i32 = 0,
        unk30 "Unk30": f32 = 0.0,
        unk_shorts "UnkShorts": Vec<i16> = Vec::new(),
    }

    pub enum TreeData {
        Tree(NoData) = 0, "Trees", "";
    }
}

layout! {
    Tree {
        fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30),
        list(i32, unk_shorts), align(16),
    }
}
