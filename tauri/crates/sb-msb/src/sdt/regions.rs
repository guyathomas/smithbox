//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, structs, NoData, Shape};
use sb_io::Vector3;

sections! { type_data }

entries! {
    Regions "POINT_PARAM_ST" version 35, names Utf16 unique,
    kind |r| u32 at 8;
    label |v| format!("{} {} {}", v.kind().name, v.shape.name(), v.name);

    /// A point or volume that triggers some sort of interaction.
    pub struct Region as "SoulsFormats.MSBS+Region" {
        /// The name of this entry.
        name "Name": String = String::from("Region: InvasionPoint"),
        /// The shape of the region.
        shape "Shape": Shape = Shape::Point {},
        /// The location of the region.
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// The rotiation of the region, in degrees.
        rotation "Rotation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        unk2c "Unk2C": i32 = 0,
        /// Controls whether the region is active in different ceremonies.
        map_studio_layer "MapStudioLayer": u32 = 4294967295,
        unk_a "UnkA": Vec<i16> = Vec::new(),
        unk_b "UnkB": Vec<i16> = Vec::new(),
        /// If specified, the region is only active when the part is loaded.
        activation_part_name "ActivationPartName" [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part")]:
            Option<String> = None,
        activation_part_index "ActivationPartIndex": i32 = 0,
        /// Identifies the region in event scripts.
        entity_id "EntityID": i32 = -1,
    }

    pub enum RegionData {
        /// A point where a player can invade your world.
        InvasionPoint(InvasionPoint) = 1, "InvasionPoints", "Region: InvasionPoint";
        EnvironmentMapPoint(EnvironmentMapPoint) = 2, "EnvironmentMapPoints", "Region: EnvironmentMapPoint";
        /// An area where a sound plays.
        Sound(Sound) = 4, "Sounds", "Region: Sound";
        /// A point where a particle effect can play.
        SFX(SFX) = 5, "SFX", "Region: SFX";
        WindSFX(WindSFX) = 6, "WindSFX", "Region: WindSFX";
        /// A point where the player can spawn into the map.
        SpawnPoint(SpawnPoint) = 8, "SpawnPoints", "Region: SpawnPoint";
        /// A point along an NPC patrol path.
        PatrolRoute(NoData) = 11, "PatrolRoutes", "Region: PatrolRoute";
        /// A point the player can be warped to.
        WarpPoint(NoData) = 13, "WarpPoints", "Region: WarpPoint";
        /// An area that triggers enemies when entered.
        ActivationArea(NoData) = 14, "ActivationAreas", "Region: ActivationArea";
        /// A generic area used by event scripts.
        Event(NoData) = 15, "Events", "Region: Event";
        Logic(NoData) = 0, "Logic", "Region: Logic";
        EnvironmentMapEffectBox(EnvironmentMapEffectBox) = 17, "EnvironmentMapEffectBoxes",
            "Region: EnvironmentMapEffectBox";
        WindArea(NoData) = 18, "WindAreas", "Region: WindArea";
        /// An area where sound is muffled.
        MufflingBox(MufflingBox) = 20, "MufflingBoxes", "Region: MufflingBox";
        /// An entrance to a muffling box.
        MufflingPortal(MufflingPortal) = 21, "MufflingPortals", "Region: MufflingPortal";
        SoundSpaceOverride(SoundSpaceOverride) = 23, "SoundSpaceOverrides", "Region: SoundSpaceOverride";
        MufflingPlane(NoData) = 24, "MufflingPlanes", "Region: MufflingPlane";
        PartsGroupArea(PartsGroupArea) = 25, "PartsGroupAreas", "Region: PartsGroupArea";
        AutoDrawGroupPoint(AutoDrawGroupPoint) = 26, "AutoDrawGroupPoints", "Region: AutoDrawGroupPoint";
        /// Most likely an unused region.
        Other(NoData) = 4294967295, "Others", "Region: Other";
    }
}

layout! {
    Region {
        offset(name), kind(u32), id(i32), shape_kind(u32, shape), fields(position, rotation, unk2c),
        offset(base_data1), offset(base_data2), consts(i32: -1), fields(map_studio_layer), offset(shape_data: shape),
        offset(base_data3), offset(type_data: type_data),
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
            shown_refs(i32, Parts, activation_part_name, activation_part_index), fields(entity_id),
        },
        unless_kind(PatrolRoute, WarpPoint, ActivationArea, Event, Logic, WindArea, MufflingPlane, Other) {
            when_kind(SoundSpaceOverride, PartsGroupArea, AutoDrawGroupPoint) {
                align(8),
            },
        },
        at(type_data: type_data) {
            section(type_data),
        },
        align(8),
    }
}

structs! {
    /// A point where a player can invade your world.
    pub struct InvasionPoint as "SoulsFormats.MSBS+Region+InvasionPoint" {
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
    pub struct EnvironmentMapPoint as "SoulsFormats.MSBS+Region+EnvironmentMapPoint" {
        unk_t00 "UnkT00": f32 = 0.0,
        unk_t04 "UnkT04": i32 = 0,
        unk_t0c "UnkT0C": i32 = 0,
        unk_t10 "UnkT10": f32 = 0.0,
        unk_t14 "UnkT14": f32 = 0.0,
        unk_t18 "UnkT18": i32 = 0,
        unk_t1c "UnkT1C": i32 = 0,
        unk_t20 "UnkT20": i32 = 0,
        unk_t24 "UnkT24": i32 = 0,
        unk_t28 "UnkT28": i32 = 0,
    }
}

layout! {
    EnvironmentMapPoint in Section {
        type_data {
            fields(unk_t00, unk_t04), consts(i32: -1),
            fields(unk_t0c, unk_t10, unk_t14, unk_t18, unk_t1c, unk_t20, unk_t24, unk_t28), consts(i32: -1),
            pattern(0x10, 0x00),
        }
    }
}

structs! {
    /// An area where a sound plays.
    pub struct Sound as "SoulsFormats.MSBS+Region+Sound" {
        /// The category of the sound.
        sound_type "SoundType": i32 = 0,
        /// The ID of the sound.
        sound_id "SoundID": i32 = 0,
        /// References to other regions used to build a composite shape.
        child_region_names "ChildRegionNames" (private_set)
            [MSBReference(ReferenceType = "SoulsFormats.MSBS+Region")]: [Option<String>; 16] = [const { None }; 16],
        unk_t48 "UnkT48": i32 = 0,
    }
}

layout! {
    Sound in Section {
        type_data {
            fields(sound_type, sound_id), refs(i32, Regions, child_region_names), fields(unk_t48),
        }
    }
}

structs! {
    /// A point where a particle effect can play.
    pub struct SFX as "SoulsFormats.MSBS+Region+SFX" {
        /// The ID of the particle effect FFX.
        effect_id "EffectID": i32 = 0,
        unk_t04 "UnkT04": i32 = 0,
        /// Whether the effect is off until activated.
        start_disabled "StartDisabled": i32 = 0,
    }
}

layout! {
    SFX in Section {
        type_data {
            fields(effect_id, unk_t04), consts(i32: -1, -1, -1), fields(start_disabled),
        }
    }
}

structs! {
    pub struct WindSFX as "SoulsFormats.MSBS+Region+WindSFX" {
        /// ID of the effect FFX.
        effect_id "EffectID": i32 = 0,
        /// Reference to a WindArea region.
        wind_area_name "WindAreaName" [MSBReference(ReferenceType = "SoulsFormats.MSBS+Region")]:
            Option<String> = None,
        wind_area_index "WindAreaIndex": i32 = 0,
        unk_t18 "UnkT18": f32 = 0.0,
    }
}

layout! {
    WindSFX in Section {
        type_data {
            fields(effect_id), pattern(0x10, 0xFF), shown_refs(i32, Regions, wind_area_name, wind_area_index),
            fields(unk_t18), consts(i32: 0),
        }
    }
}

structs! {
    /// A point where the player can spawn into the map.
    pub struct SpawnPoint as "SoulsFormats.MSBS+Region+SpawnPoint" {
    }
}

layout! {
    SpawnPoint in Section {
        type_data {
            consts(i32: -1, 0, 0, 0),
        }
    }
}

structs! {
    pub struct EnvironmentMapEffectBox as "SoulsFormats.MSBS+Region+EnvironmentMapEffectBox" {
        /// Distance from camera required before enabling envmap. 0 = always enabled.
        display_distance "DisplayDistance": f32 = 0.0,
        /// Distance it takes for an envmap to fully transition into view.
        fade_distance "FadeDistance": f32 = 0.0,
        parallax_correction "ParallaxCorrection": u8 = 0,
        priority "Priority": u8 = 0,
        unk_t0a "UnkT0A": i16 = 0,
        unk_t24 "UnkT24": i32 = 0,
        /// Strength of ambient diffuse light.
        ambient_diffuse_intensity "AmbientDiffuseIntensity": f32 = 0.0,
        /// Strength of ambient specular light.
        ambient_specular_intensity "AmbientSpecularIntensity": f32 = 0.0,
    }
}

layout! {
    EnvironmentMapEffectBox in Section {
        type_data {
            fields(display_distance, fade_distance, parallax_correction, priority, unk_t0a), pattern(0x18, 0x00),
            fields(unk_t24, ambient_diffuse_intensity, ambient_specular_intensity), consts(i32: 0),
        }
    }
}

structs! {
    /// An area where sound is muffled.
    pub struct MufflingBox as "SoulsFormats.MSBS+Region+MufflingBox" {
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
    /// An entrance to a muffling box.
    pub struct MufflingPortal as "SoulsFormats.MSBS+Region+MufflingPortal" {
        unk_t00 "UnkT00": i32 = 0,
    }
}

layout! {
    MufflingPortal in Section {
        type_data {
            fields(unk_t00), consts(i32: 0),
        }
    }
}

structs! {
    pub struct SoundSpaceOverride as "SoulsFormats.MSBS+Region+SoundSpaceOverride" {
        /// Unknown, probably a soundspace type.
        unk_t00 "UnkT00": u8 = 0,
        /// Unknown, probably a soundspace type.
        unk_t01 "UnkT01": u8 = 0,
    }
}

layout! {
    SoundSpaceOverride in Section {
        type_data {
            fields(unk_t00, unk_t01), pattern(0x1E, 0x00),
        }
    }
}

structs! {
    pub struct PartsGroupArea as "SoulsFormats.MSBS+Region+PartsGroupArea" {
        unk_t00 "UnkT00": i64 = 0,
    }
}

layout! {
    PartsGroupArea in Section {
        type_data {
            fields(unk_t00),
        }
    }
}

structs! {
    pub struct AutoDrawGroupPoint as "SoulsFormats.MSBS+Region+AutoDrawGroupPoint" {
        unk_t00 "UnkT00": i64 = 0,
    }
}

layout! {
    AutoDrawGroupPoint in Section {
        type_data {
            fields(unk_t00), pattern(0x18, 0x00),
        }
    }
}
