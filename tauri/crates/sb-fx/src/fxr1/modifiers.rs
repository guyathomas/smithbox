wire_enum! {
    /// Changes what an action does.
    Modifier {
        FxModifier0TrimParamList = 0 { unk: int }
        FxModifier1MoveEffect = 1 {
            unk1: int,
            unk2: int,
            unk3: int,
            offset_x: single,
            offset_y: single,
            unk6: single,
            unk7: int,
            unk8: single,
            unk9: single,
            unk10: single,
            unk11: single,
        }
        FxModifier2SetLifetime = 2 {
            lifetime: single,
            unk2: single,
            unk3: int,
            unk4: single,
            unk5: byte,
            unk6: byte + short_zero,
        }
        FxModifier3 = 3 { unk1: single, unk2: int, unk3: single, unk4: int }
        FxModifier4 = 4 { unk: int }
        FxModifier5 = 5 { unk: int }
        FxModifier6SetLifetimeB = 6 { unk1: single, unk2: int }
        FxModifier7 = 7 { unk: int }
    }
}
