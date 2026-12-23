wire_enum! {
    /// A value of an action, which can change over time.
    Field {
        /// Constant.
        ConstFloatSequence = 0 { ticks: direct_float_ticks }
        FloatSequence = 4 { ticks: direct_float_ticks }
        RangedFloatSequence = 5 { ticks: direct_float_ticks, min: single, max: single }
        FloatSequenceEx = 6 { ticks: direct_float_ticks, resource_index: int }
        RangedFloatSequenceEx = 7 { ticks: direct_float_ticks, min: single, max: single, resource_index: int }
        Float3Sequence = 8 { ticks: direct_float3_ticks }
        RangedFloat3Sequence = 9 { ticks: direct_float3_ticks, min: single, max: single }
        /// Constant, repeats.
        RepeatingConstFloatSequence = 12 { ticks: direct_float_ticks }
        /// Repeats.
        RepeatingFloatSequence = 16 { ticks: direct_float_ticks }
        RangedFloatSequenceB = 17 { ticks: direct_float_ticks, min: single, max: single }
        /// Only in DS1R.
        NewFloat3Sequence = 20 { ticks: direct_float3_ticks }
        ConstFloat = 24 { value: single }
        FieldType25 = 25 { base: single, min: single, max: single }
        FieldType26 = 26 { unk1: single, unk2: int }
        FieldType27 = 27 { unk1: single, unk2: single, unk3: single, resource_index: int }
        /// Has no value.
        Empty = 28 {}
    }
}
