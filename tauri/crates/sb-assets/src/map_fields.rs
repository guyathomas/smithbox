//! Access by C# name to the light files beside an MSB, for the properties, searches and comparisons of the Map Editor.
//!
//! - Left out is `Compression`, which reading gives beside the file.
//! - Each new light has another unique ID, so the default of its parts is only that of one light.

use crate::util::enums;
use crate::{Btab, BtabEntry, Btl, Light, LightType};

enums! {
    LightType: U32 LIGHT_TYPE as "SoulsFormats.BTL+LightType" { Point Spot Directional }
}

sb_fields::fields! {
    Btl as "SoulsFormats.BTL" {
        version "Version",
        light_size "LightSize",
        long_offsets "LongOffsets",
        lights "Lights",
    }
    Light as "SoulsFormats.BTL+Light" {
        name "Name",
        r#type "Type",
        position "Position",
        rotation "Rotation" [RotationRadians],
        radius "Radius",
        diffuse_color "DiffuseColor" [SupportsAlpha(Supports = "False")],
        diffuse_power "DiffusePower",
        specular_color "SpecularColor" [SupportsAlpha(Supports = "False")],
        specular_power "SpecularPower",
        cast_shadows "CastShadows",
        shadow_color "ShadowColor" [SupportsAlpha(Supports = "True")],
        flicker_interval_min "FlickerIntervalMin",
        flicker_interval_max "FlickerIntervalMax",
        flicker_brightness_mult "FlickerBrightnessMult",
        vertical_fov "VerticalFov",
        horizontal_fov "HorizontalFov",
        near_distance "NearDistance",
        event_id "EventID",
        translucency_intensity "TranslucencyIntensity",
        translucency_power "TranslucencyPower",
        shadow_depth_bias "ShadowDepthBias",
        shadow_model_cull_flip "ShadowModelCullFlip",
        source_radius "SourceRadius",
        shadow_intensity "ShadowIntensity",
        bakes_irradiance_volume_direct "BakesIrradianceVolumeDirect",
        bakes_irradiance_volume_indirect "BakesIrradianceVolumeIndirect",
        caches_shadow "CachesShadow",
        bakes_shadow "BakesShadow",
        view_distance "ViewDistance",
        irradiance_volume_direct_scale "IrradianceVolumeDirectScale",
        irradiance_volume_indirect_scale "IrradianceVolumeIndirectScale",
        scattering_scale "ScatteringScale",
        scattering_flicker_influence "ScatteringFlickerInfluence",
        scattering_g "ScatteringG",
        overrides_scattering_g "OverridesScatteringG",
        anti_exposure_rate "AntiExposureRate",
        shadow_spec_level "ShadowSpecLevel",
        unk_e5 "UnkE5",
        uses_projection_texture "UsesProjectionTexture",
        projection_texture_name "ProjectionTextureName",
        unk1c "Unk1C",
        unk30 "Unk30",
        unk34 "Unk34",
        unk50 "Unk50",
        unk54 "Unk54",
        unk5c "Unk5C",
        unk64 "Unk64",
        unk68 "Unk68",
        unk70 "Unk70",
        unk84 "Unk84",
        unk88 "Unk88",
        unk90 "Unk90",
        lighting_model "LightingModel",
        unk_a1 "UnkA1",
        unk_e8 "UnkE8",
        unk_ec "UnkEC",
        unique_id_time "UniqueIdTime",
        unique_id_part1 "UniqueIdPart1",
        unique_id_part2 "UniqueIdPart2",
        unique_id_part3 "UniqueIdPart3",
    }
    Btab as "SoulsFormats.BTAB" {
        big_endian "BigEndian",
        long_format "LongFormat",
        entries "Entries",
    }
    BtabEntry as "SoulsFormats.BTAB+Entry" {
        part_name "PartName",
        material_name "MaterialName",
        atlas_id "AtlasID",
        uv_offset "UVOffset",
        uv_scale "UVScale",
    }
}
