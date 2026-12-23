use super::read::Source;
use super::write::Unit;
use super::{ContainerId, Field};
use sb_io::{Error, Result};
use serde::{Deserialize, Serialize};

/// The values of an action. Not in v2, where they are the container's nodes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionData {
    /// The container it was read as a part of. A save writes the one that refers to it instead.
    pub parent_container: Option<ContainerId>,
    pub resources: Vec<ResourceEntry>,
    pub data: ActionParams,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourceEntry {
    pub unk: i32,
    pub data: Field,
}

macro_rules! action_params {
    ($($name:ident = $id:literal,)*) => {
        /// What an action's values are, by its type.
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        pub enum ActionParams {
            $($name(Box<$name>),)*
        }

        impl ActionParams {
            /// The id its type is stored as.
            pub fn type_id(&self) -> i32 {
                match self {
                    $(Self::$name(_) => $id,)*
                }
            }

            pub(super) fn read(r: &mut Source, type_id: i32) -> Result<Self> {
                match type_id {
                    $($id => $name::read(r).map(|data| Self::$name(Box::new(data))),)*
                    _ => Err(Error::invalid_data(format!("{type_id} is not a known type of action data"))),
                }
            }

            pub(super) fn write<'a>(&'a self, w: &mut Unit<'a>) -> Result<()> {
                match self {
                    $(Self::$name(data) => data.write(w),)*
                }
            }
        }
    };
}

action_params! {
    ClusterAppearancePointSpriteActionData27 = 27,
    ClusterEmitterConeActionData28 = 28,
    ClusterEmitterSquareActionData29 = 29,
    ClusterEmitterCircleActionData30 = 30,
    ClusterEmitterSphereActionData31 = 31,
    ClusterEmitterBoxActionData32 = 32,
    ParticleAppearanceTracerActionData40 = 40,
    ParticleAppearanceDistortionActionData43 = 43,
    ClusterMovementAccelerationActionData55 = 55,
    ParticleAppearanceBillboardActionData59 = 59,
    FxActionData61 = 61,
    FxActionData66 = 66,
    ClusterAppearanceMultiTexBillboardActionData70 = 70,
    ClusterAppearanceBillboardActionData71 = 71,
    ClusterMovementWobblingActionData84 = 84,
    ClusterMovementPartialFollowActionData105 = 105,
    ParticleAppearanceRadialBlurActionData107 = 107,
    Particle3DActionData108 = 108,
    FxActionData117 = 117,
}

wire_structs! {
    /// More values at the end of some types' data in DS1R (and everywhere files are wide).
    Ds1rExtraNodes {
        ds1r_color_mod_r: field,
        ds1r_color_mod_g: field,
        ds1r_color_mod_b: field,
        ds1r_color_mod_a: field,
        ds1r_color_mod_mult: field,
        unk6: single,
        unk7: int,
        unk8: int,
        unk9: int,
        unk10: int,
        unk11: int,
    }

    ClusterAppearancePointSpriteActionData27 {
        duration: single,
        duration_mult: single,
        duration_variance: single + zero,
        render_depth: single + wide_zero,
        texture_id: int,
        blend_mode: int + varint_zero,
        scale: field,
        scale_mult: field,
        color1_r: field,
        color1_g: field,
        color1_b: field,
        color1_a: field,
        color2_r: field,
        color2_g: field,
        color2_b: field,
        color2_a: field,
        unk8: int,
        unk9: int,
        unk10: int,
        unk11: single,
        ds1r_data: extra_nodes,
    }
    ClusterEmitterConeActionData28 {
        emitter_degree: field,
        emitter_spread: field,
        emitter_speed: field,
        emitter_direction_mode: varint,
    }
    ClusterEmitterSquareActionData29 {
        emitter_size: field,
        emitter_degree: field,
        emitter_spread: field,
        emitter_distribution_mode: field,
        emitter_speed: field,
        emitter_direction_mode: int,
    }
    ClusterEmitterCircleActionData30 {
        emitter_radius: field,
        emitter_degree: field,
        emitter_spread: field,
        emitter_speed: field,
        emitter_distribution: single,
        emitter_distribution_mode: int,
        emitter_direction_mode: varint,
    }
    ClusterEmitterSphereActionData31 {
        emitter_radius: field,
        emitter_degree: field,
        emitter_spread: field,
        emitter_speed: field,
        emitter_distribution_mode: int,
        emitter_movement_mode: int,
    }
    ClusterEmitterBoxActionData32 {
        emitter_size_x: field,
        emitter_size_y: field,
        emitter_size_z: field,
        emitter_degree: field,
        emitter_spread: field,
        emitter_speed: field,
        emitter_distribution_mode: int,
        emitter_movement_mode: int,
    }
    ParticleAppearanceTracerActionData40 {
        ds1r_unk0: single,
        duration: single,
        texture_id: int + zero,
        orientation_mode: int,
        blend_mode: int,
        trail_thickness: varint,
        scale1_x: field,
        scale1_y: field,
        scale2_x: field,
        scale2_y: field,
        unk7: single,
        trail_max_time: single,
        trail_length: int,
        unk10: int + varint_zero,
        color_r: field,
        color_g: field,
        color_b: field,
        color_a: field,
        unk12: int,
        unk13: int + varint_zero,
        unk14: field,
        unk15: int,
        unk16: single,
        trail_fade_in: field,
        trail_fade_out: field,
        trail_fade_mode: varint,
        ds1r_data: extra_nodes,
    }
    ParticleAppearanceDistortionActionData43 {
        unk1: single + zero + zero,
        texture_id1: int,
        texture_id2: int,
        distortion_mode: int,
        shape_mode: int,
        orientation_mode: int,
        blend_mode: varint,
        scale_x: field,
        scale_y: field,
        scale_z: field,
        stretching_distance: field,
        distortion_intensity: field,
        wobbling_speed: field,
        wobbling_radius: field,
        wave_spreed: field,
        flow_speed: field,
        color_r: field,
        color_g: field,
        color_b: field,
        color_a: field,
        unk8: varint,
    }
    ClusterMovementAccelerationActionData55 {
        gravity: field,
        movement_falloff: field,
        movement_falloff_mult: field + zero,
        phase_shift: single,
    }
    ParticleAppearanceBillboardActionData59 {
        unk1: single + zero,
        texture_id: int + zero,
        orientation_mode: int,
        blend_mode: int,
        scale_x: field,
        scale_y: field,
        rot_x: field,
        rot_y: field,
        rot_z: field,
        anim_frame_slice_count_per_row: int,
        anim_frame_total_count: int,
        anim_frame_initial: field,
        anim_frame_timeline: field,
        uv_shift_x: field,
        uv_shift_y: field,
        color_r: field,
        color_g: field,
        color_b: field,
        color_a: field,
        unk8: int,
        unk9: int + zero,
        unk10: int,
        unk11: single,
        ds1r_unk12: int,
        ds1r_data: extra_nodes,
    }
    FxActionData61 {
        [zero zero]
        model_id: int,
        orientation: int,
        blend_mode: int,
        unk3_1: int,
        unk3_2: varint,
        scale1_x: field,
        scale1_y: field,
        scale1_z: field + zero + zero,
        unk5: int,
        unk6: single + varint_zero,
        unk7: field,
        anim_frame_slice_count_per_row: int,
        anim_frame_total_count: int,
        anim_frame_initial: field,
        anim_frame_timeline: field,
        uv_shift_x: field,
        uv_shift_y: field,
        uv_scroll_x: field,
        uv_scroll_y: field,
        color_r: field,
        color_g: field,
        color_b: field,
        color_a: field,
        unk11: int,
        unk12: int + zero + zero,
        ds1r_data: extra_nodes,
    }
    FxActionData66 {
        duration: single,
        unk1: single,
        ds1r_unk2: single,
        attached_bool: int,
        unk4: single,
        unk5: int,
        ds1r_unk5b: wide_varint,
        unk6_1: field,
        unk6_2: field,
        unk6_3: field,
        unk6_4: field,
        unk6_5: field,
        unk6_6: field,
        unk6_7: field,
        unk6_8: field,
        unk6_9: field,
        unk6_10: field,
        unk6_11: field,
        unk6_12: field,
        unk6_13: field,
        unk6_14: field,
        unk6_15: field,
        unk6_16: field,
        unk6_17: field,
        unk6_18: field,
        color1_r: field,
        color1_g: field,
        color1_b: field,
        color1_a: field,
        color2_r: field,
        color2_g: field,
        color2_b: field,
        color2_a: field + zero + wide_zero,
        ds1r_data: extra_nodes,
    }
    ClusterAppearanceMultiTexBillboardActionData70 {
        duration: single,
        duration_mult: single,
        lifetime_variance: single,
        attached_bool: int,
        render_depth: single + wide_zero,
        texture_id1: int,
        texture_id2: int,
        texture_id3: int,
        orientation_mode: int,
        blend_mode: int,
        unk8: int,
        scale1_x: field,
        scale1_y: field,
        scale2_x: field,
        scale2_y: field,
        rot_x: field,
        rot_y: field,
        rot_z: field,
        rot_speed_x: field,
        rot_speed_y: field,
        rot_speed_z: field,
        tex1_uv_offset_x: field,
        tex1_uv_offset_y: field,
        tex1_uv_scroll_x: field,
        tex1_uv_scroll_y: field,
        tex2_uv_offset_x: field,
        tex2_uv_offset_y: field,
        tex2_uv_scroll_x: field,
        tex2_uv_scroll_y: field,
        tex3_uv_offset_x: field,
        tex3_uv_offset_y: field,
        tex3_uv_scroll_x: field,
        tex3_uv_scroll_y: field,
        color1_r: field,
        color1_g: field,
        color1_b: field,
        color1_a: field,
        color2_r: field,
        color2_g: field,
        color2_b: field,
        color2_a: field,
        unk10: int + zero + zero + zero + zero + wide_zero + wide_zero + wide_zero + wide_zero,
        unk11: int,
        unk12: int,
        unk13: int,
        unk14: single,
        alpha_mode: int,
        saturation: single,
        unk17: int,
        ds1r_data: extra_nodes,
    }
    ClusterAppearanceBillboardActionData71 {
        duration: single,
        duration_mult: single,
        lifetime_variance: single,
        attached_bool: int,
        render_depth: single + wide_zero,
        texture_id: int,
        unk7: int,
        orientation_mode: int,
        blend_mode: int,
        unk10: int + wide_zero,
        scale1_x: field,
        scale1_y: field,
        scale2_x: field,
        scale2_y: field,
        rot_x: field,
        rot_y: field,
        rot_z: field,
        rot_speed_x: field,
        rot_speed_y: field,
        rot_speed_z: field,
        anim_frame_slice_count_per_row: int,
        anim_frame_total_count: int,
        anim_frame_initial: field,
        anim_frame_timeline: field,
        color1_r: field,
        color1_g: field,
        color1_b: field,
        color1_a: field,
        color2_r: field,
        color2_g: field,
        color2_b: field,
        color2_a: field,
        ds1r_unk_a1: wide_int,
        ds1r_unk_a2: wide_int,
        ds1r_unk_a3: wide_int,
        ds1r_unk_a4: wide_int,
        unk15: int + zero + zero + zero + zero,
        unk16: int,
        unk17: int,
        unk18: int,
        unk19: single,
        alpha_mode: int,
        saturation: single,
        unk22: int,
        ds1r_data: extra_nodes,
    }
    ClusterMovementWobblingActionData84 {
        gravity: field,
        movement_falloff: field,
        movement_falloff_mult: field + zero,
        phase_shift: single,
        turn_angle: field,
        turn_interval: varint,
    }
    ClusterMovementPartialFollowActionData105 {
        gravity: field,
        movement_falloff: field,
        movement_falloff_mult: field + zero,
        phase_shift: single,
        turn_angle: field,
        turn_interval: varint,
        follow_rate: field,
    }
    ParticleAppearanceRadialBlurActionData107 {
        render_depth: single + zero,
        texture_id: int,
        distortion_mode: int,
        scale1_x: field,
        scale1_y: field,
        scale1_z: field,
        color_r: field,
        color_g: field,
        color_b: field,
        color_a: field,
    }
    Particle3DActionData108 {
        duration: single,
        duration_mult: single,
        lifetime_variance: single,
        attached_bool: int,
        unk5: single + wide_zero,
        model_id: int,
        orientation_mode: int,
        blend_mode: int,
        unk8: int,
        ds1r_unk8b: varint,
        scale1_x: field,
        scale1_y: field,
        scale1_z: field,
        scale2_x: field,
        scale2_y: field,
        scale2_z: field,
        rot_x: field,
        rot_y: field,
        rot_z: field,
        rot_speed_x: field,
        rot_speed_y: field,
        rot_speed_z: field,
        anim_frame_slice_count_per_row: int,
        anim_frame_total_count: int,
        anim_frame_initial: field,
        anim_frame_timeline: field,
        uv_offset_x: field,
        uv_offset_y: field,
        uv_scroll_x: field,
        uv_scroll_y: field,
        color1_r: field,
        color1_g: field,
        color1_b: field,
        color1_a: field,
        color2_r: field,
        color2_g: field,
        color2_b: field,
        color2_a: field,
        unk12: int,
        unk13: int,
        unk14: int,
        unk15: single,
        unk16: varint,
        ds1r_data: extra_nodes,
    }
    FxActionData117 {
        unk1_1: field,
        unk1_2: field,
        unk1_3: field,
        unk1_4: field,
        unk1_5: field,
        unk1_6: field,
        unk2: int,
        unk3: int,
        unk4: field,
    }
}

/// The order the games' tool wrote the fields' data in, as the fields' positions in the action data. Types that aren't
/// there have theirs in field order.
#[rustfmt::skip]
pub(super) fn field_data_order(type_id: i32, wide: bool) -> Option<&'static [usize]> {
    Some(match (wide, type_id) {
        (false, 28) => &[60, 28, 36, 44],
        (false, 30) => &[76, 28, 36, 44, 52],
        (false, 31) => &[72, 28, 36, 44, 52],
        (false, 43) => &[64, 72, 80, 88, 112, 136, 144, 152, 160, 96, 104, 120, 128],
        (false, 61) => &[224, 232, 240, 56, 64, 72, 132, 140, 148, 156, 164, 172, 180, 188],
        (false, 70) => &[
            72, 80, 88, 96, 104, 112, 120, 128, 136, 144, 248, 256, 264, 272, 280, 288, 296, 304, 160, 168, 176, 184,
            192, 200, 208, 216, 224, 232, 240,
        ],
        (false, 71) => &[
            288, 308, 316, 324, 332, 340, 348, 68, 76, 84, 92, 100, 108, 116, 124, 132, 140, 172, 180, 188, 196, 204,
            212, 220, 228, 156, 164,
        ],
        (false, 108) => &[
            312, 316, 320, 324, 332, 340, 348, 356, 68, 76, 84, 92, 100, 108, 116, 124, 132, 140, 148, 156, 172, 180,
            188, 196, 204, 212, 220, 228, 236, 244, 252, 260, 268, 276,
        ],
        (true, 27) => &[88, 104, 120, 136, 152, 168, 184, 200, 216, 232, 264, 280, 296, 328, 312],
        (true, 28) => &[108, 48, 64, 80],
        (true, 32) => &[156, 48, 64, 80, 96, 112, 128],
        (true, 40) => &[80, 96, 128, 168, 184, 200, 216, 248, 272, 288, 312, 328, 344, 376, 360],
        (true, 43) => &[88, 104, 120, 136, 184, 232, 248, 264, 280, 152, 168, 200, 216],
        (true, 59) => &[72, 88, 104, 120, 176, 224, 240, 256, 272, 312, 328, 344, 376, 360],
        (true, 70) => &[
            96, 112, 128, 144, 160, 176, 192, 208, 224, 240, 448, 464, 480, 496, 512, 528, 544, 560, 256, 272, 288, 304,
            320, 336, 352, 368, 384, 400, 416, 432, 640, 656, 672, 704, 688,
        ],
        (true, 71) => &[
            96, 112, 128, 144, 160, 176, 192, 208, 224, 240, 296, 312, 328, 344, 360, 376, 392, 408, 264, 280, 488, 504,
            520, 552, 536,
        ],
        _ => return None,
    })
}
