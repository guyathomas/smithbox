//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use super::hooks;
use crate::{entries, layout, sections, structs};
use sb_io::{Color, Vector2, Vector3};

sections! { type_data }

entries! {
    Events "EVENT_PARAM_ST" version 5, names Utf16 as_is,
    kind |r| u8 at r.varint_size() + 4;
    label |v| format!("[ID {}] {} \"{}\"", v.event_id, v.kind().name, v.name);

    /// An abstract entity that controls map properties or behaviors.
    pub struct Event as "SoulsFormats.MSB2+Event" {
        /// Uniquely identifies the event in the map.
        event_id "EventID": i32 = -1,
        /// The name of this entry; should generally be unique.
        name "Name": String = String::from("Event: Light"),
    }

    pub enum EventData {
        Light(Light) = 1, "Lights", "Event: Light";
        Shadow(Shadow) = 2, "Shadows", "Event: Shadow";
        Fog(Fog) = 3, "Fogs", "Event: Fog";
        /// Sets the background color of the map when no models are in the way.
        MapColor(MapColor) = 4, "BGColors", "Event: MapColor";
        /// Sets the origin of the map; already factored into MSB positions but affects BTL.
        MapOffset(MapOffset) = 5, "MapOffsets", "Event: MapOffset";
        /// Unknown exactly what this is for.
        Warp(Warp) = 6, "Warps", "Event: Warp";
        /// Unknown if this does anything.
        CheapMode(CheapMode) = 7, "CheapModes", "Event: CheapMode";
    }
}

layout! {
    Event {
        offset(name), fields(event_id), kind(u8), consts(u8: 0), id(i16), offset(type_data),
        when(!long) {
            consts(i32: 0, 0),
        },
        at(name) {
            raw_name(utf16), align(varint),
        },
        at(type_data) {
            section(type_data),
        },
    }
}

structs! {
    pub struct Light as "SoulsFormats.MSB2+Event+Light" {
        data_id "DataID": i8 = 0,
        type_id "TypeID": i8 = 0,
        angle_0 "Angle_0": Vector2 = Vector2::new(0.0, 0.0),
        diffuse_color_0 "DiffuseColor_0": Color = Color { r: 0, g: 0, b: 0, a: 0 },
        specular_color_0 "SpecularColor_0": Color = Color { r: 0, g: 0, b: 0, a: 0 },
        angle_1 "Angle_1": Vector2 = Vector2::new(0.0, 0.0),
        diffuse_color_1 "DiffuseColor_1": Color = Color { r: 0, g: 0, b: 0, a: 0 },
        specular_color_1 "SpecularColor_1": Color = Color { r: 0, g: 0, b: 0, a: 0 },
        sphere_color_0 "SphereColor_0": Color = Color { r: 0, g: 0, b: 0, a: 0 },
        sphere_color_1 "SphereColor_1": Color = Color { r: 0, g: 0, b: 0, a: 0 },
        ambient_reflection_color "AmbientReflectionColor": Color = Color { r: 0, g: 0, b: 0, a: 0 },
        ambient_reflection_strength "AmbientReflectionStrength": f32 = 0.0,
        track_camera_direction "TrackCameraDirection": i8 = 0,
        dummy00 "Dummy00" (hidden): [u8; 2] = [0; 2],
        dummy0 "Dummy0" (hidden): [u32; 2] = [0; 2],
        dummy1 "Dummy1" (hidden): [u32; 2] = [0; 2],
    }
}

layout! {
    Light in Section {
        type_data {
            fields(data_id, type_id, dummy00, angle_0), color(RGBA, diffuse_color_0), color(RGBA, specular_color_0),
            fields(dummy0, angle_1), color(RGBA, diffuse_color_1), color(RGBA, specular_color_1), fields(dummy1),
            color(RGBA, sphere_color_0), color(RGBA, sphere_color_1), color(RGBA, ambient_reflection_color),
            fields(ambient_reflection_strength, track_camera_direction), pattern(0x3B, 0x00),
        }
    }
}

structs! {
    pub struct Shadow as "SoulsFormats.MSB2+Event+Shadow" {
        light_id "LightID": u8 = 0,
        fade_start "FadeStart": f32 = 0.0,
        fade_distance "FadeDistance": f32 = 0.0,
        depth_offset "DepthOffset": f32 = 0.0,
        parsed_depth_offset "ParsedDepthOffset": f32 = 0.0,
        calibrate_far_rate "CalibrateFarRate": f32 = 0.0,
        gradient_factor "GradientFactor": f32 = 0.0,
        volume_depth "VolumeDepth": f32 = 0.0,
        color "Color": Color = Color { r: 0, g: 0, b: 0, a: 0 },
    }
}

layout! {
    Shadow in Section {
        type_data {
            hook(shadow_type_data), fields(fade_start, fade_distance, depth_offset), hook(shadow_type_data_2),
            fields(calibrate_far_rate, gradient_factor), consts(i32: 0), fields(volume_depth), color(RGBA, color),
            pattern(0x18, 0x00),
        }
    }
}

structs! {
    pub struct Fog as "SoulsFormats.MSB2+Event+Fog" {
        data_id "DataID": u8 = 0,
        color "Color" [SupportsAlpha(Supports = "True")]: Color = Color { r: 0, g: 0, b: 0, a: 0 },
        distance "Distance": f32 = 0.0,
        height_base "HeightBase": f32 = 0.0,
        height_density "HeightDensity": f32 = 0.0,
        is_upper "IsUpper": i8 = 0,
        alpha "Alpha": u8 = 0,
        contrast "Contrast": u8 = 0,
    }
}

layout! {
    Fog in Section {
        type_data {
            fields(data_id), consts(u8: 0, 0, 0), color(RGBA, color),
            fields(distance, height_base, height_density, is_upper, alpha, contrast), pattern(0x11, 0x00),
        }
    }
}

structs! {
    /// Sets the background color of the map when no models are in the way.
    pub struct MapColor as "SoulsFormats.MSB2+Event+MapColor" {
        color "Color": Color = Color { r: 0, g: 0, b: 0, a: 0 },
    }
}

layout! {
    MapColor in Section {
        type_data {
            color(RGBA, color), pattern(0x24, 0x00),
        }
    }
}

structs! {
    /// Sets the origin of the map; already factored into MSB positions but affects BTL.
    pub struct MapOffset as "SoulsFormats.MSB2+Event+MapOffset" {
        translation "Translation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
    }
}

layout! {
    MapOffset in Section {
        type_data {
            fields(translation), consts(i32: 0),
        }
    }
}

structs! {
    /// Unknown exactly what this is for.
    pub struct Warp as "SoulsFormats.MSB2+Event+Warp" {
        unk_t00 "UnkT00": u8 = 0,
        /// Presumably the position to be warped to.
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
    }
}

layout! {
    Warp in Section {
        type_data {
            fields(unk_t00), consts(u8: 0, 0, 0), fields(position),
        }
    }
}

structs! {
    /// Unknown if this does anything.
    pub struct CheapMode as "SoulsFormats.MSB2+Event+CheapMode" {
        unk_t00 "UnkT00": i16 = 0,
    }
}

layout! {
    CheapMode in Section {
        type_data {
            fields(unk_t00), pattern(0xE, 0x00),
        }
    }
}
