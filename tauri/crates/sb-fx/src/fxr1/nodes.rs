wire_enum! {
    /// A value, a condition or a call. The types FXR v1 doesn't have say so.
    Node {
        IntNode = 1 { value: varint }
        IntArrayNode = 2 { values: ints }
        IntSequenceNode3 = 3 { ticks: int_ticks }
        /// Only in v2.
        IntSequenceNode4 = 4 { ticks: int_ticks }
        IntSequenceNode5 = 5 { ticks: int_ticks }
        IntSequenceNode6 = 6 { ticks: int_ticks }
        FloatNode = 7 { value: varint_single }
        IntSequenceNode9 = 9 { ticks: int_ticks }
        /// Only in v2.
        FloatSequenceNode10 = 10 { ticks: float_ticks }
        FloatSequenceNode11 = 11 { ticks: float_ticks }
        FloatSequenceNode12 = 12 { ticks: float_ticks }
        Float3SequenceNode13 = 13 { ticks: float3_ticks }
        Float3SequenceNode14 = 14 { ticks: float3_ticks }
        /// Only in v2, where `unk` is always 0.
        ColorNode15 = 15 { unk: varint, r: single, g: single, b: single, a: single }
        /// Only in v2.
        ColorSequenceNode17 = 17 { ticks: color_ticks }
        ColorSequenceNode19 = 19 { ticks: color_ticks }
        ColorSequenceNode20 = 20 { ticks: color_ticks }
        Color3SequenceNode21 = 21 { ticks: color3_ticks }
        Color3SequenceNode22 = 22 { ticks: color3_ticks }
        ColorSequenceNode27 = 27 { ticks: color_ticks }
        ColorSequenceNode28 = 28 { ticks: color_ticks }
        Color3SequenceNode29 = 29 { ticks: color3_ticks }
        /// Only in v2.
        Color3SequenceNode30 = 30 { ticks: color3_ticks }
        /// Starts another effect.
        EffectCallNode = 37 { effect_id: varint, container: container_pointer, unk: varint }
        ActionCallNode = 38 { action_type: varint, container: container_pointer, unk: varint }
        /// Only in v2.
        TextureNode40 = 40 { texture_id: varint }
        IntNode41 = 41 { value: varint }
        IndexedIntNode = 44 { r#type: short, index: short + garbage }
        IndexedIntArrayNode = 45 { r#type: short, index: short + garbage }
        IndexedIntSequenceNode = 46 { r#type: short, index: short + garbage }
        IndexedFloatNode = 47 { r#type: short, index: short + garbage }
        IndexedEffectNode = 59 { r#type: short, index: short + garbage }
        IndexedActionNode = 60 { r#type: short, index: short + garbage }
        IndexedSoundIdNode = 66 { r#type: short, index: short + garbage }
        SoundIdNode68 = 68 { sound_id: varint }
        SoundIdNode69 = 69 { sound_id: varint }
        TickNode = 70 { tick: varint_single }
        IndexedTickNode = 71 { r#type: short, index: short + garbage }
        Int2Node = 79 { x: int, y: int }
        Float2Node = 81 { x: single, y: single }
        /// A value and a factor for it. Only in v2.
        FloatWrapNode82 = 82 { node: node, value: varint_single }
        /// Two colours. Only in v2, where `unk` is always 0.
        Color2Node83 = 83 { unk: varint, values: singles }
        /// A value and a colour to multiply it with. Only in v2.
        ColorWrapNode84 = 84 { node: node, r: single, g: single, b: single, a: single }
        Tick2Node = 85 { tick1: single, tick2: single }
        IndexedTick2Node = 87 { r#type: short, index: short + garbage }
        IntSequenceNode89 = 89 { ticks: int_ticks + varint_one + varint_zero }
        FloatSequenceNodeNode91 = 91 { ticks: float_ticks + varint_one, node: node }
        FloatSequenceNodeNode95 = 95 { ticks: float_ticks + varint_one, node: node }
        IntNode111 = 111 { value: varint }
        EmptyNode112 = 112 {}
        EmptyNode113 = 113 {}
        UnkIndexedValueNode114 = 114 { r#type: short, index: short + garbage }
        UnkIndexedValueNode115 = 115 { r#type: short, index: short + garbage }
        /// Greater than or equal to.
        Node2Node120 = 120 { node1: node, node2: node }
        /// Greater than.
        Node2Node121 = 121 { node1: node, node2: node }
        /// Less than or equal to.
        Node2Node122 = 122 { node1: node, node2: node }
        /// Less than.
        Node2Node123 = 123 { node1: node, node2: node }
        /// Equal to.
        Node2Node124 = 124 { node1: node, node2: node }
        /// Not equal to. Not used by any of the games' files.
        Node2Node125 = 125 { node1: node, node2: node }
        /// And.
        Node2Node126 = 126 { node1: node, node2: node }
        /// Or.
        Node2Node127 = 127 { node1: node, node2: node }
        NodeNode128 = 128 { node: node }
        EmptyNode129 = 129 {}
        EmptyNode130 = 130 {}
        EmptyNode131 = 131 {}
        EmptyNode132 = 132 {}
        /// The root of an effect: a state machine that starts at the first state.
        EffectCreateNode133 = 133 {
            effect_id: varint + v1_zeros,
            /// Only in v2, like the two after it. They are always 0, 0 and 96.
            v2_unk10: v2_varint,
            v2_unk18: v2_varint,
            v2_unk20: v2_varint,
            /// Not in v2.
            unk: v1_varint,
            container1: container,
            /// Not in v2.
            container2: v1_container,
            states: states,
            /// A container node of type 141. Only in v2.
            v2_node: v2_node,
        }
        /// The root of an effect that has several: each node is one.
        EffectCreateNode134 = 134 { effect_id: varint, unk: varint, nodes: nodes }
        EmptyNode136 = 136 {}
        FxNode137 = 137 { unk1: varint, unk2: varint, unk3: varint }
        FxNode138 = 138 { unk1: varint }
        FxNode139 = 139 { unk1: varint }
        FxNode140 = 140 { unk1: int, unk2: int }
        ;
        /// Unknown. Only in v2, where every root has one of type 141, and they are nested in each other.
        ContainerNode(141..=148) { unk: varint, container: container }
        /// Only in v2.
        RangedFloat3SequenceNode(149 | 150) { #[serde(flatten)] ticks: ranged_float3_ticks }
        /// Only in v2.
        RangedColor3SequenceNode(151 | 152) { #[serde(flatten)] ticks: ranged_color3_ticks }
    }
}
