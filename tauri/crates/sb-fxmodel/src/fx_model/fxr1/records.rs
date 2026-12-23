//! The values of action data and modifiers, by the names that C# has for their fields.
//!
//! C# also shows an `Unk6` in the data of type 71, which isn't in the files.

use super::stored::Stored;
use sb_fx::fxr1::{ActionData, ActionParams, Ds1rExtraNodes, Field, Modifier};

/// A value of a record.
pub(super) struct RecordValue<'a> {
    pub name: String,
    /// The type of the field it is a part of. None for a plain number.
    pub field_type: Option<i32>,
    pub stored: Stored<'a>,
}

/// The values of action data. Those that only DS1R has are left out of narrow files.
pub(super) fn data_values(data: &mut ActionData, is_wide: bool) -> Vec<RecordValue<'_>> {
    let mut values = Vec::new();
    for (name, member) in data_members(&mut data.data) {
        if is_wide || !name.starts_with("DS1R") {
            member.add_values(name.into(), &mut values);
        }
    }
    for (i, resource) in data.resources.iter_mut().enumerate() {
        Member::from(&mut resource.unk).add_values(format!("Resource{i} Unk"), &mut values);
        Member::from(&mut resource.data).add_values(format!("Resource{i}"), &mut values);
    }
    values
}

/// Those that are only shown for DS1R.
pub(super) fn ds1r_values(data: &mut ActionData) -> Vec<RecordValue<'_>> {
    data_values(data, true).into_iter().filter(|value| value.name.starts_with("DS1R")).collect()
}

pub(super) fn modifier_values(modifier: &mut Modifier) -> Vec<RecordValue<'_>> {
    let mut values = Vec::new();
    for (name, member) in modifier_members(modifier) {
        member.add_values(name.into(), &mut values);
    }
    values
}

/// What a record is for, by its name.
pub(super) fn slot(name: &str) -> Option<&'static str> {
    if name.contains("Emitter") {
        Some("Emitter")
    } else if name.contains("Movement") {
        Some("Movement")
    } else if name.contains("Appearance") || name.starts_with("Particle3D") {
        Some("Appearance")
    } else {
        None
    }
}

enum Member<'a> {
    Plain(Stored<'a>),
    Field(&'a mut Field),
    Extra(&'a mut Option<Ds1rExtraNodes>),
}

impl<'a> Member<'a> {
    fn add_values(self, name: String, values: &mut Vec<RecordValue<'a>>) {
        match self {
            Self::Plain(stored) => values.push(RecordValue { name, field_type: None, stored }),
            Self::Field(field) => {
                let field_type = Some(field.type_id());
                let parts = Stored::of_field(field).into_iter();
                values.extend(parts.map(|(part, stored)| RecordValue {
                    name: format!("{name}{part}"),
                    field_type,
                    stored,
                }));
            }
            Self::Extra(extra) => {
                for (name, member) in extra.iter_mut().flat_map(extra_members) {
                    member.add_values(format!("DS1R {name}"), values);
                }
            }
        }
    }
}

impl<'a> From<&'a mut i32> for Member<'a> {
    fn from(number: &'a mut i32) -> Self {
        Self::Plain(Stored::int(number))
    }
}

impl<'a> From<&'a mut u8> for Member<'a> {
    fn from(number: &'a mut u8) -> Self {
        Self::Plain(Stored::byte(number))
    }
}

impl<'a> From<&'a mut f32> for Member<'a> {
    fn from(number: &'a mut f32) -> Self {
        Self::Plain(Stored::float(number))
    }
}

impl<'a> From<&'a mut Field> for Member<'a> {
    fn from(field: &'a mut Field) -> Self {
        Self::Field(field)
    }
}

impl<'a> From<&'a mut Option<Ds1rExtraNodes>> for Member<'a> {
    fn from(extra: &'a mut Option<Ds1rExtraNodes>) -> Self {
        Self::Extra(extra)
    }
}

fn extra_members(extra: &mut Ds1rExtraNodes) -> Vec<(&'static str, Member<'_>)> {
    macro_rules! members {
        ($($field:ident $name:literal,)*) => { vec![$(($name, (&mut extra.$field).into()),)*] };
    }
    members! {
        ds1r_color_mod_r "DS1R_ColorModR", ds1r_color_mod_g "DS1R_ColorModG", ds1r_color_mod_b "DS1R_ColorModB",
        ds1r_color_mod_a "DS1R_ColorModA", ds1r_color_mod_mult "DS1R_ColorModMult", unk6 "Unk6", unk7 "Unk7",
        unk8 "Unk8", unk9 "Unk9", unk10 "Unk10", unk11 "Unk11",
    }
}

macro_rules! modifiers {
    ($($type:ident $type_name:literal { $($field:ident $name:literal,)* })*) => {
        /// What its class is called in C#, without the type. Empty if that is all it is called.
        pub(super) fn modifier_name(modifier: &Modifier) -> &'static str {
            match modifier {
                $(Modifier::$type { .. } => $type_name,)*
            }
        }

        fn modifier_members(modifier: &mut Modifier) -> Vec<(&'static str, Member<'_>)> {
            match modifier {
                $(Modifier::$type { $($field),* } => vec![$(($name, $field.into()),)*],)*
            }
        }
    };
}

modifiers! {
    FxModifier0TrimParamList "TrimParamList" {
        unk "Unk",
    }
    FxModifier1MoveEffect "MoveEffect" {
        unk1 "Unk1", unk2 "Unk2", unk3 "Unk3", offset_x "OffsetX", offset_y "OffsetY", unk6 "Unk6", unk7 "Unk7",
        unk8 "Unk8", unk9 "Unk9", unk10 "Unk10", unk11 "Unk11",
    }
    FxModifier2SetLifetime "SetLifetime" {
        lifetime "Lifetime", unk2 "Unk2", unk3 "Unk3", unk4 "Unk4", unk5 "Unk5", unk6 "Unk6",
    }
    FxModifier3 "" {
        unk1 "Unk1", unk2 "Unk2", unk3 "Unk3", unk4 "Unk4",
    }
    FxModifier4 "" {
        unk "Unk",
    }
    FxModifier5 "" {
        unk "Unk",
    }
    FxModifier6SetLifetimeB "SetLifetimeB" {
        unk1 "Unk1", unk2 "Unk2",
    }
    FxModifier7 "" {
        unk "Unk",
    }
}

macro_rules! action_data {
    ($($type:ident $type_name:literal { $($field:ident $name:literal,)* })*) => {
        /// What its class is called in C#, without what they all end with.
        pub(super) fn data_name(data: &ActionParams) -> &'static str {
            match data {
                $(ActionParams::$type(_) => $type_name,)*
            }
        }

        fn data_members(data: &mut ActionParams) -> Vec<(&'static str, Member<'_>)> {
            match data {
                $(ActionParams::$type(data) => vec![$(($name, (&mut data.$field).into()),)*],)*
            }
        }
    };
}

action_data! {
    ClusterAppearancePointSpriteActionData27 "ClusterAppearancePointSprite" {
        duration "Duration", duration_mult "DurationMult", duration_variance "DurationVariance",
        render_depth "RenderDepth", texture_id "TextureID", blend_mode "BlendMode", scale "Scale",
        scale_mult "ScaleMult", color1_r "Color1R", color1_g "Color1G", color1_b "Color1B", color1_a "Color1A",
        color2_r "Color2R", color2_g "Color2G", color2_b "Color2B", color2_a "Color2A", unk8 "Unk8", unk9 "Unk9",
        unk10 "Unk10", unk11 "Unk11", ds1r_data "DS1RData",
    }
    ClusterEmitterConeActionData28 "ClusterEmitterCone" {
        emitter_degree "EmitterDegree", emitter_spread "EmitterSpread", emitter_speed "EmitterSpeed",
        emitter_direction_mode "EmitterDirectionMode",
    }
    ClusterEmitterSquareActionData29 "ClusterEmitterSquare" {
        emitter_size "EmitterSize", emitter_degree "EmitterDegree", emitter_spread "EmitterSpread",
        emitter_distribution_mode "EmitterDistributionMode", emitter_speed "EmitterSpeed",
        emitter_direction_mode "EmitterDirectionMode",
    }
    ClusterEmitterCircleActionData30 "ClusterEmitterCircle" {
        emitter_radius "EmitterRadius", emitter_degree "EmitterDegree", emitter_spread "EmitterSpread",
        emitter_speed "EmitterSpeed", emitter_distribution "EmitterDistribution",
        emitter_distribution_mode "EmitterDistributionMode", emitter_direction_mode "EmitterDirectionMode",
    }
    ClusterEmitterSphereActionData31 "ClusterEmitterSphere" {
        emitter_radius "EmitterRadius", emitter_degree "EmitterDegree", emitter_spread "EmitterSpread",
        emitter_speed "EmitterSpeed", emitter_distribution_mode "EmitterDistributionMode",
        emitter_movement_mode "EmitterMovementMode",
    }
    ClusterEmitterBoxActionData32 "ClusterEmitterBox" {
        emitter_size_x "EmitterSizeX", emitter_size_y "EmitterSizeY", emitter_size_z "EmitterSizeZ",
        emitter_degree "EmitterDegree", emitter_spread "EmitterSpread", emitter_speed "EmitterSpeed",
        emitter_distribution_mode "EmitterDistributionMode", emitter_movement_mode "EmitterMovementMode",
    }
    ParticleAppearanceTracerActionData40 "ParticleAppearanceTracer" {
        ds1r_unk0 "DS1R_Unk0", duration "Duration", texture_id "TextureID", orientation_mode "OrientationMode",
        blend_mode "BlendMode", trail_thickness "TrailThickness", scale1_x "Scale1X", scale1_y "Scale1Y",
        scale2_x "Scale2X", scale2_y "Scale2Y", unk7 "Unk7", trail_max_time "TrailMaxTime", trail_length "TrailLength",
        unk10 "Unk10", color_r "ColorR", color_g "ColorG", color_b "ColorB", color_a "ColorA", unk12 "Unk12",
        unk13 "Unk13", unk14 "Unk14", unk15 "Unk15", unk16 "Unk16", trail_fade_in "TrailFadeIn",
        trail_fade_out "TrailFadeOut", trail_fade_mode "TrailFadeMode", ds1r_data "DS1RData",
    }
    ParticleAppearanceDistortionActionData43 "ParticleAppearanceDistortion" {
        unk1 "Unk1", texture_id1 "TextureID1", texture_id2 "TextureID2", distortion_mode "DistortionMode",
        shape_mode "ShapeMode", orientation_mode "OrientationMode", blend_mode "BlendMode", scale_x "ScaleX",
        scale_y "ScaleY", scale_z "ScaleZ", stretching_distance "StretchingDistance",
        distortion_intensity "DistortionIntensity", wobbling_speed "WobblingSpeed", wobbling_radius "WobblingRadius",
        wave_spreed "WaveSpreed", flow_speed "FlowSpeed", color_r "ColorR", color_g "ColorG", color_b "ColorB",
        color_a "ColorA", unk8 "Unk8",
    }
    ClusterMovementAccelerationActionData55 "ClusterMovementAcceleration" {
        gravity "Gravity", movement_falloff "MovementFalloff", movement_falloff_mult "MovementFalloffMult",
        phase_shift "PhaseShift",
    }
    ParticleAppearanceBillboardActionData59 "ParticleAppearanceBillboard" {
        unk1 "Unk1", texture_id "TextureID", orientation_mode "OrientationMode", blend_mode "BlendMode",
        scale_x "ScaleX", scale_y "ScaleY", rot_x "RotX", rot_y "RotY", rot_z "RotZ",
        anim_frame_slice_count_per_row "AnimFrameSliceCountPerRow", anim_frame_total_count "AnimFrameTotalCount",
        anim_frame_initial "AnimFrameInitial", anim_frame_timeline "AnimFrameTimeline", uv_shift_x "UVShiftX",
        uv_shift_y "UVShiftY", color_r "ColorR", color_g "ColorG", color_b "ColorB", color_a "ColorA", unk8 "Unk8",
        unk9 "Unk9", unk10 "Unk10", unk11 "Unk11", ds1r_unk12 "DS1R_Unk12", ds1r_data "DS1RData",
    }
    FxActionData61 "FX" {
        model_id "ModelID", orientation "Orientation", blend_mode "BlendMode", unk3_1 "Unk3_1", unk3_2 "Unk3_2",
        scale1_x "Scale1X", scale1_y "Scale1Y", scale1_z "Scale1Z", unk5 "Unk5", unk6 "Unk6", unk7 "Unk7",
        anim_frame_slice_count_per_row "AnimFrameSliceCountPerRow", anim_frame_total_count "AnimFrameTotalCount",
        anim_frame_initial "AnimFrameInitial", anim_frame_timeline "AnimFrameTimeline", uv_shift_x "UVShiftX",
        uv_shift_y "UVShiftY", uv_scroll_x "UVScrollX", uv_scroll_y "UVScrollY", color_r "ColorR", color_g "ColorG",
        color_b "ColorB", color_a "ColorA", unk11 "Unk11", unk12 "Unk12", ds1r_data "DS1RData",
    }
    FxActionData66 "FX" {
        duration "Duration", unk1 "Unk1", ds1r_unk2 "DS1R_Unk2", attached_bool "AttachedBool", unk4 "Unk4", unk5 "Unk5",
        ds1r_unk5b "DS1R_Unk5B", unk6_1 "Unk6_1", unk6_2 "Unk6_2", unk6_3 "Unk6_3", unk6_4 "Unk6_4", unk6_5 "Unk6_5",
        unk6_6 "Unk6_6", unk6_7 "Unk6_7", unk6_8 "Unk6_8", unk6_9 "Unk6_9", unk6_10 "Unk6_10", unk6_11 "Unk6_11",
        unk6_12 "Unk6_12", unk6_13 "Unk6_13", unk6_14 "Unk6_14", unk6_15 "Unk6_15", unk6_16 "Unk6_16",
        unk6_17 "Unk6_17", unk6_18 "Unk6_18", color1_r "Color1R", color1_g "Color1G", color1_b "Color1B",
        color1_a "Color1A", color2_r "Color2R", color2_g "Color2G", color2_b "Color2B", color2_a "Color2A",
        ds1r_data "DS1RData",
    }
    ClusterAppearanceMultiTexBillboardActionData70 "ClusterAppearanceMultiTexBillboard" {
        duration "Duration", duration_mult "DurationMult", lifetime_variance "LifetimeVariance",
        attached_bool "AttachedBool", render_depth "RenderDepth", texture_id1 "TextureID1", texture_id2 "TextureID2",
        texture_id3 "TextureID3", orientation_mode "OrientationMode", blend_mode "BlendMode", unk8 "Unk8",
        scale1_x "Scale1X", scale1_y "Scale1Y", scale2_x "Scale2X", scale2_y "Scale2Y", rot_x "RotX", rot_y "RotY",
        rot_z "RotZ", rot_speed_x "RotSpeedX", rot_speed_y "RotSpeedY", rot_speed_z "RotSpeedZ",
        tex1_uv_offset_x "Tex1UVOffsetX", tex1_uv_offset_y "Tex1UVOffsetY", tex1_uv_scroll_x "Tex1UVScrollX",
        tex1_uv_scroll_y "Tex1UVScrollY", tex2_uv_offset_x "Tex2UVOffsetX", tex2_uv_offset_y "Tex2UVOffsetY",
        tex2_uv_scroll_x "Tex2UVScrollX", tex2_uv_scroll_y "Tex2UVScrollY", tex3_uv_offset_x "Tex3UVOffsetX",
        tex3_uv_offset_y "Tex3UVOffsetY", tex3_uv_scroll_x "Tex3UVScrollX", tex3_uv_scroll_y "Tex3UVScrollY",
        color1_r "Color1R", color1_g "Color1G", color1_b "Color1B", color1_a "Color1A", color2_r "Color2R",
        color2_g "Color2G", color2_b "Color2B", color2_a "Color2A", unk10 "Unk10", unk11 "Unk11", unk12 "Unk12",
        unk13 "Unk13", unk14 "Unk14", alpha_mode "AlphaMode", saturation "Saturation", unk17 "Unk17",
        ds1r_data "DS1RData",
    }
    ClusterAppearanceBillboardActionData71 "ClusterAppearanceBillboard" {
        duration "Duration", duration_mult "DurationMult", lifetime_variance "LifetimeVariance",
        attached_bool "AttachedBool", render_depth "RenderDepth", texture_id "TextureID", unk7 "Unk7",
        orientation_mode "OrientationMode", blend_mode "BlendMode", unk10 "Unk10", scale1_x "Scale1X",
        scale1_y "Scale1Y", scale2_x "Scale2X", scale2_y "Scale2Y", rot_x "RotX", rot_y "RotY", rot_z "RotZ",
        rot_speed_x "RotSpeedX", rot_speed_y "RotSpeedY", rot_speed_z "RotSpeedZ",
        anim_frame_slice_count_per_row "AnimFrameSliceCountPerRow", anim_frame_total_count "AnimFrameTotalCount",
        anim_frame_initial "AnimFrameInitial", anim_frame_timeline "AnimFrameTimeline", color1_r "Color1R",
        color1_g "Color1G", color1_b "Color1B", color1_a "Color1A", color2_r "Color2R", color2_g "Color2G",
        color2_b "Color2B", color2_a "Color2A", ds1r_unk_a1 "DS1R_UnkA1", ds1r_unk_a2 "DS1R_UnkA2",
        ds1r_unk_a3 "DS1R_UnkA3", ds1r_unk_a4 "DS1R_UnkA4", unk15 "Unk15", unk16 "Unk16", unk17 "Unk17", unk18 "Unk18",
        unk19 "Unk19", alpha_mode "AlphaMode", saturation "Saturation", unk22 "Unk22", ds1r_data "DS1RData",
    }
    ClusterMovementWobblingActionData84 "ClusterMovementWobbling" {
        gravity "Gravity", movement_falloff "MovementFalloff", movement_falloff_mult "MovementFalloffMult",
        phase_shift "PhaseShift", turn_angle "TurnAngle", turn_interval "TurnInterval",
    }
    ClusterMovementPartialFollowActionData105 "ClusterMovementPartialFollow" {
        gravity "Gravity", movement_falloff "MovementFalloff", movement_falloff_mult "MovementFalloffMult",
        phase_shift "PhaseShift", turn_angle "TurnAngle", turn_interval "TurnInterval", follow_rate "FollowRate",
    }
    ParticleAppearanceRadialBlurActionData107 "ParticleAppearanceRadialBlur" {
        render_depth "RenderDepth", texture_id "TextureID", distortion_mode "DistortionMode", scale1_x "Scale1X",
        scale1_y "Scale1Y", scale1_z "Scale1Z", color_r "ColorR", color_g "ColorG", color_b "ColorB", color_a "ColorA",
    }
    Particle3DActionData108 "Particle3D" {
        duration "Duration", duration_mult "DurationMult", lifetime_variance "LifetimeVariance",
        attached_bool "AttachedBool", unk5 "Unk5", model_id "ModelID", orientation_mode "OrientationMode",
        blend_mode "BlendMode", unk8 "Unk8", ds1r_unk8b "DS1R_Unk8B", scale1_x "Scale1X", scale1_y "Scale1Y",
        scale1_z "Scale1Z", scale2_x "Scale2X", scale2_y "Scale2Y", scale2_z "Scale2Z", rot_x "RotX", rot_y "RotY",
        rot_z "RotZ", rot_speed_x "RotSpeedX", rot_speed_y "RotSpeedY", rot_speed_z "RotSpeedZ",
        anim_frame_slice_count_per_row "AnimFrameSliceCountPerRow", anim_frame_total_count "AnimFrameTotalCount",
        anim_frame_initial "AnimFrameInitial", anim_frame_timeline "AnimFrameTimeline", uv_offset_x "UVOffsetX",
        uv_offset_y "UVOffsetY", uv_scroll_x "UVScrollX", uv_scroll_y "UVScrollY", color1_r "Color1R",
        color1_g "Color1G", color1_b "Color1B", color1_a "Color1A", color2_r "Color2R", color2_g "Color2G",
        color2_b "Color2B", color2_a "Color2A", unk12 "Unk12", unk13 "Unk13", unk14 "Unk14", unk15 "Unk15",
        unk16 "Unk16", ds1r_data "DS1RData",
    }
    FxActionData117 "FX" {
        unk1_1 "Unk1_1", unk1_2 "Unk1_2", unk1_3 "Unk1_3", unk1_4 "Unk1_4", unk1_5 "Unk1_5", unk1_6 "Unk1_6",
        unk2 "Unk2", unk3 "Unk3", unk4 "Unk4",
    }
}
