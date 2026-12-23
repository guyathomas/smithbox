//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use super::hooks;
use crate::{entries, layout, sections, structs, NoData, Shape};
use sb_io::Vector3;

sections! { type_data }

entries! {
    Regions "POINT_PARAM_ST" version 3, names Utf16 unique,
    kind |r| u32 at 8;
    label |v| format!("{} {} : {}", v.kind().name, v.shape.name(), v.name);

    /// A point or volumetric area used for a variety of purposes.
    pub struct Region as "SoulsFormats.MSB3+Region" {
        /// The name of this region.
        name "Name": String = String::from("Region: InvasionPoint"),
        unk2c "Unk2C": i32 = 0,
        /// The shape of this region.
        shape "Shape": Shape = Shape::Point {},
        /// Controls whether the event is present in different ceremonies. Maybe only used for Messages?
        map_studio_layer "MapStudioLayer": u32 = 4294967295,
        /// Center of the region.
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Rotation of the region, in degrees.
        rotation "Rotation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        unk_a "UnkA": Vec<i16> = Vec::new(),
        unk_b "UnkB": Vec<i16> = Vec::new(),
        /// Region is inactive unless this part is drawn; null for always active.
        activation_part_name "ActivationPartName" [MSBReference(ReferenceType = "SoulsFormats.MSB3+Part")]:
            Option<String> = None,
        activation_part_index "ActivationPartIndex": i32 = 0,
        /// An ID used to identify this region in event scripts.
        entity_id "EntityID": i32 = -1,
    }

    pub enum RegionData {
        /// A point where other players invade your world.
        InvasionPoint(InvasionPoint) = 1, "InvasionPoints", "Region: InvasionPoint";
        EnvironmentMapPoint(EnvironmentMapPoint) = 2, "EnvironmentMapPoints", "Region: EnvironmentMapPoint";
        /// A region that plays a sound while you're in it.
        Sound(Sound) = 4, "Sounds", "Region: Sound";
        /// A region that plays a special effect.
        SFX(SFX) = 5, "SFX", "Region: SFX";
        /// Unknown exactly what this does.
        WindSFX(WindSFX) = 6, "WindSFX", "Region: WindSFX";
        /// A region where players enter the map.
        SpawnPoint(SpawnPoint) = 8, "SpawnPoints", "Region: SpawnPoint";
        /// An orange developer message.
        Message(Message) = 9, "Messages", "Region: Message";
        /// A point in a patrol route.
        PatrolRoute(NoData) = 11, "PatrolRoutes", "Region: PatrolRoute";
        MovementPoint(NoData) = 12, "MovementPoints", "Region: MovementPoint";
        /// Unknown; seems to be used for moving enemies around.
        WarpPoint(NoData) = 13, "WarpPoints", "Region: WarpPoint";
        /// Triggers an enemy when entered.
        ActivationArea(NoData) = 14, "ActivationAreas", "Region: ActivationArea";
        /// Any kind of region for use with event scripts.
        Event(NoData) = 15, "Events", "Region: Event";
        /// Unknown; only used 3 times in Catacombs.
        Logic(NoData) = 0, "Logic", "Region: Logic";
        EnvironmentMapEffectBox(EnvironmentMapEffectBox) = 17, "EnvironmentMapEffectBoxes",
            "Region: EnvironmentMapEffectBox";
        /// Unknown; each WindSFX has a reference to a WindArea.
        WindArea(NoData) = 18, "WindAreas", "Region: WindArea";
        /// Muffles environmental sound while inside it.
        MufflingBox(MufflingBox) = 20, "MufflingBoxes", "Region: MufflingBox";
        /// A region leading into a MufflingBox.
        MufflingPortal(MufflingPortal) = 21, "MufflingPortals", "Region: MufflingPortal";
        /// Most likely an unused region.
        Other(NoData) = 4294967295, "Others", "Region: Other";
    }
}

layout! {
    Region {
        offset(name), kind(u32), id(i32), simple_shape_kind(u32, shape), fields(position, rotation, unk2c),
        offset(base_data1), offset(base_data2), consts(i32: -1), fields(map_studio_layer), offset(shape_data: shape),
        offset(base_data3), offset(type_data: any), hook(region),
        at(name) {
            name(utf16), align(4),
        },
        at(base_data1) {
            list(i16, unk_a), align(4),
        },
        at(base_data2) {
            list(i16, unk_b), align(8),
        },
        at(shape_data: shape) {
            shape_data(shape),
        },
        at(base_data3) {
            shown_refs(i32, Parts, activation_part_name, activation_part_index), fields(entity_id), hook(region_2),
        },
        hook(region_3), hook(region_4), align(8),
    }
}

structs! {
    /// A point where other players invade your world.
    pub struct InvasionPoint as "SoulsFormats.MSB3+Region+InvasionPoint" {
        /// Not sure what this does.
        priority "Priority": i32 = 0,
    }
}

layout! {
    InvasionPoint in Section {
        type_data {
            fields(priority),
        }
    }
}

structs! {
    pub struct EnvironmentMapPoint as "SoulsFormats.MSB3+Region+EnvironmentMapPoint" {
        /// Whether or not the UnkFlags will be written to the file.
        save_type_data "SaveTypeData": bool = true,
        /// Unknown; observed values 0x80 and 0x100.
        unk_t00 "UnkT00": i32 = 128,
    }
}

layout! {
    EnvironmentMapPoint in Section {
        type_data {
            hook(environment_map_point_type_data), fields(unk_t00), consts(i32: 0),
        }
    }
}

structs! {
    /// A region that plays a sound while you're in it.
    pub struct Sound as "SoulsFormats.MSB3+Region+Sound" {
        /// Type of sound in this region; determines mixing behavior like muffling.
        sound_type "SoundType": u32 = 0,
        /// ID of the sound to play in this region, or 0 for child regions.
        sound_id "SoundID": i32 = 0,
        /// Names of other Sound regions which extend this one.
        child_region_names "ChildRegionNames" (private_set)
            [MSBReference(ReferenceType = "SoulsFormats.MSB3+Region")]: [Option<String>; 16] = [const { None }; 16],
    }
}

layout! {
    Sound in Section {
        type_data {
            fields(sound_type, sound_id), refs(i32, Regions, child_region_names),
        }
    }
}

structs! {
    /// A region that plays a special effect.
    pub struct SFX as "SoulsFormats.MSB3+Region+SFX" {
        /// The ID of the .fxr file to play in this region.
        effect_id "EffectID": i32 = -1,
        unk_t04 "UnkT04": i32 = -1,
        /// If true, the effect is off by default until enabled by event scripts.
        start_disabled "StartDisabled": bool = false,
    }
}

layout! {
    SFX in Section {
        type_data {
            fields(effect_id, unk_t04), consts(i32: -1, -1, -1), flag(i32, start_disabled),
        }
    }
}

structs! {
    /// Unknown exactly what this does.
    pub struct WindSFX as "SoulsFormats.MSB3+Region+WindSFX" {
        /// ID of an .fxr file.
        effect_id "EffectID": i32 = -1,
        /// Name of a corresponding WindArea region.
        wind_area_name "WindAreaName" [MSBReference(ReferenceType = "SoulsFormats.MSB3+Region+WindArea")]:
            Option<String> = None,
        wind_area_index "WindAreaIndex": i32 = 0,
    }
}

layout! {
    WindSFX in Section {
        type_data {
            fields(effect_id), consts(i32: -1, -1, -1, -1), shown_refs(i32, Regions, wind_area_name, wind_area_index),
            consts(f32: -1.0),
        }
    }
}

structs! {
    /// A region where players enter the map.
    pub struct SpawnPoint as "SoulsFormats.MSB3+Region+SpawnPoint" {
        /// Unknown; seems kind of like a region index, but also kind of doesn't.
        unk_t00 "UnkT00": i32 = -1,
    }
}

layout! {
    SpawnPoint in Section {
        type_data {
            fields(unk_t00), consts(i32: 0, 0, 0),
        }
    }
}

structs! {
    /// An orange developer message.
    pub struct Message as "SoulsFormats.MSB3+Region+Message" {
        /// ID of the message's text in the FMGs.
        message_id "MessageID": i16 = -1,
        /// Unknown. Always 0 or 2.
        unk_t02 "UnkT02": i16 = 0,
        /// Whether the message requires Seek Guidance to appear.
        hidden "Hidden": bool = false,
    }
}

layout! {
    Message in Section {
        type_data {
            fields(message_id, unk_t02), flag(i32, hidden),
        }
    }
}

structs! {
    pub struct EnvironmentMapEffectBox as "SoulsFormats.MSB3+Region+EnvironmentMapEffectBox" {
        /// Distance from camera required before enabling envmap. 0 = always enabled.
        enable_dist "EnableDist": f32 = 0.0,
        /// Distance it takes for an envmap to fully transition into view.
        transition_dist "TransitionDist": f32 = 0.0,
        unk_t08 "UnkT08": bool = false,
        unk_t09 "UnkT09": u8 = 0,
        unk_t0a "UnkT0A": i16 = 0,
    }
}

layout! {
    EnvironmentMapEffectBox in Section {
        type_data {
            fields(enable_dist, transition_dist, unk_t08, unk_t09, unk_t0a), consts(i32: 0, 0, 0, 0, 0, 0, 0, 0),
        }
    }
}

structs! {
    /// Muffles environmental sound while inside it.
    pub struct MufflingBox as "SoulsFormats.MSB3+Region+MufflingBox" {
        unk_t00 "UnkT00": i32 = 0,
    }
}

layout! {
    MufflingBox in Section {
        type_data {
            fields(unk_t00),
        }
    }
}

structs! {
    /// A region leading into a MufflingBox.
    pub struct MufflingPortal as "SoulsFormats.MSB3+Region+MufflingPortal" {
        unk_t00 "UnkT00": i32 = 0,
    }
}

layout! {
    MufflingPortal in Section {
        type_data {
            fields(unk_t00), consts(i32: 0, 0, 0),
        }
    }
}
