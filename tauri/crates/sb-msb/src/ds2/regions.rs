//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, enums, layout, sections, structs, NoData, Shape};
use sb_io::{Color, Vector3};

sections! { type_data }

entries! {
    Regions "POINT_PARAM_ST" version 5, names Utf16 as_is,
    kind |r| u8 at r.varint_size() + 2;
    label |v| format!("{} {} \"{}\"", v.kind().name, v.shape.name(), v.name);

    /// A point or volume that triggers some behavior.
    pub struct Region as "SoulsFormats.MSB2+Region" {
        /// The name of this entry; should generally be unique.
        name "Name": String = String::from("Region: Region0"),
        number "Number": i16 = 0,
        shape "Shape": Shape = Shape::Point {},
        unique_id "UniqueID": i16 = 0,
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        rotation "Rotation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        layer1 "Layer1": i8 = 0,
        layer2 "Layer2": i8 = 0,
        layer3 "Layer3": i8 = 0,
        layer4 "Layer4": i8 = 0,
        export_enable "ExportEnable": i8 = 0,
        /// Lost by the C#, which always writes 0.
        ignored1 "Ignored1" (hidden): i8 = 0,
        /// Lost by the C#, which always writes 0.
        ignored2 "Ignored2" (hidden): i8 = 0,
        /// Lost by the C#, which always writes 0.
        ignored3 "Ignored3" (hidden): i8 = 0,
    }

    pub enum RegionData {
        /// Unknown, names always seem to mention enemies; possibly walk points.
        Region0(NoData) = 0, "Region0s", "Region: Region0";
        /// Unknown if this does anything.
        Light(Light) = 3, "Lights", "Region: Light";
        /// Unknown, presumably the default spawn location for a map.
        StartPoint(NoData) = 5, "StartPoints", "Region: StartPoint";
        /// A sound effect that plays in a certain area.
        Sound(Sound) = 7, "Sounds", "Region: Sound";
        /// A special effect that plays at a certain region.
        SFX(SFX) = 9, "SFXs", "Region: SFX";
        /// Unknown, presumably sets wind speed/direction.
        Wind(Wind) = 13, "Winds", "Region: Wind";
        /// Unknown, names mention lightmaps and GI.
        EnvLight(EnvLight) = 14, "EnvLights", "Region: EnvLight";
        /// Unknown if this does anything.
        Fog(Fog) = 15, "Fogs", "Region: Fog";
    }
}

layout! {
    Region {
        offset(name), fields(number), kind(u8), simple_shape_kind(u8, shape), id(i16),
        fields(unique_id, position, rotation), offset(parent_list), offset(child_list),
        fields(layer1, layer2, layer3, layer4), pattern(0x10, 0x00),
        fields(export_enable, ignored1, ignored2, ignored3), pattern(0x10, 0x00), offset(shape_data: shape),
        offset(type_data: type_data), consts(i64: 0, 0),
        when(!long) {
            consts(i64: 0, 0), consts(i32: 0),
        },
        at(name) {
            raw_name(utf16), align(4),
        },
        at(parent_list) {
            consts(i32: 0),
        },
        at(child_list) {
            consts(i32: 0), align(varint),
        },
        at(shape_data: shape) {
            shape_data(shape),
        },
        at(type_data: type_data) {
            section(type_data),
        },
    }
}

structs! {
    /// Unknown if this does anything.
    pub struct Light as "SoulsFormats.MSB2+Region+Light" {
        light_type "LightType": LightType = LightType(0),
        sharpness "Sharpness": u8 = 0,
        enable_shadow "EnableShadow": i8 = 0,
        diffuse_color "DiffuseColor": Color = Color { r: 0, g: 0, b: 0, a: 0 },
        specular_color "SpecularColor": Color = Color { r: 0, g: 0, b: 0, a: 0 },
        shadow_intensity "ShadowIntensity": f32 = 0.0,
        /// Lost by the C#, which always writes 0.
        ignored1 "Ignored1" (hidden): i8 = 0,
    }
}

layout! {
    Light in Section {
        type_data {
            named(u8, light_type), fields(sharpness, enable_shadow, ignored1), color(RGBA, diffuse_color),
            color(RGBA, specular_color), fields(shadow_intensity), pattern(0x10, 0x00),
            when(long) {
                consts(i32: 0),
            },
        }
    }
}

structs! {
    /// A sound effect that plays in a certain area.
    pub struct Sound as "SoulsFormats.MSB2+Region+Sound" {
        sound_type "SoundType": SoundType = SoundType(0),
        sound_id "SoundID": u32 = 0,
        event_sound_id "EventSoundID": u32 = 0,
    }
}

layout! {
    Sound in Section {
        type_data {
            named(u32, sound_type), fields(sound_id, event_sound_id), pattern(0x14, 0x00),
        }
    }
}

structs! {
    /// A special effect that plays at a certain region.
    pub struct SFX as "SoulsFormats.MSB2+Region+SFX" {
        sfx_id "SfxID": u32 = 0,
        event_sfx_id "EventSfxID": u32 = 0,
    }
}

layout! {
    SFX in Section {
        type_data {
            fields(sfx_id, event_sfx_id), pattern(0x18, 0x00),
        }
    }
}

structs! {
    /// Unknown, presumably sets wind speed/direction.
    pub struct Wind as "SoulsFormats.MSB2+Region+Wind" {
        wind_type "WindType": WindType = WindType(0),
        wind_target_type "WindTargetType": WindTargetType = WindTargetType(0),
        priority "Priority": f32 = 0.0,
        minimum_speed "MinimumSpeed": f32 = 0.0,
        maximum_speed "MaximumSpeed": f32 = 0.0,
        frequency "Frequency": f32 = 0.0,
        gain_start_distance "GainStartDistance": f32 = 0.0,
        unk00 "Unk00" (hidden): i32 = 0,
        /// Lost by the C#, which always writes 0.
        ignored1 "Ignored1" (hidden): i8 = 0,
        /// Lost by the C#, which always writes 0.
        ignored2 "Ignored2" (hidden): i8 = 0,
    }
}

layout! {
    Wind in Section {
        type_data {
            named(u8, wind_type), named(u8, wind_target_type),
            fields(ignored1, ignored2, priority, minimum_speed, maximum_speed, frequency, gain_start_distance, unk00),
            consts(i32: 0),
        }
    }
}

structs! {
    /// Unknown, names mention lightmaps and GI.
    pub struct EnvLight as "SoulsFormats.MSB2+Region+EnvLight" {
        unk_t00 "UnkT00": i32 = 0,
        unk_t04 "UnkT04": f32 = 0.0,
        unk_t08 "UnkT08": f32 = 0.0,
    }
}

layout! {
    EnvLight in Section {
        type_data {
            fields(unk_t00, unk_t04, unk_t08), pattern(0x14, 0x00),
        }
    }
}

structs! {
    /// Unknown if this does anything.
    pub struct Fog as "SoulsFormats.MSB2+Region+Fog" {
        map_volume_fog_param_id "MapVolumeFogParamID": i32 = 0,
        unk_t04 "UnkT04": i32 = 0,
    }
}

layout! {
    Fog in Section {
        type_data {
            fields(map_volume_fog_param_id, unk_t04), pattern(0x18, 0x00),
            when(long) {
                consts(i32: 0),
            },
        }
    }
}

enums! {
    pub LightType: i8 as "SoulsFormats.MSB2+LightType" {
        OMNI "Omni" = 0,
        SPOT "Spot" = 1,
    }
}

enums! {
    pub SoundType: i32 as "SoulsFormats.MSB2+SoundType" {
        ENVIRONMENTAL "Environmental" = 0,
        BGM "BGM" = 1,
    }
}

enums! {
    pub WindType: i8 as "SoulsFormats.MSB2+WindType" {
        OMNI "Omni" = 0,
        TARGET "Target" = 1,
    }
}

enums! {
    pub WindTargetType: i8 as "SoulsFormats.MSB2+WindTargetType" {
        ALL "All" = 0,
        CLOTH_ONLY "ClothOnly" = 1,
        SFX_ONLY "SfxOnly" = 2,
        MODEL_ONLY "ModelOnly" = 3,
    }
}
