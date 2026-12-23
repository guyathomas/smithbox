/// How a game reads the light files of maps.
#[derive(Debug, Clone, Copy)]
pub struct LightRules {
    /// The newest version of lights the game tells apart
    pub newest: u32,
    /// Whether offsets take 8 bytes
    pub wide: bool,
    /// Whether the game's maps have atlases and probes
    pub atlases: bool,
    /// Whether the game's own files hold directional lights, which it skips
    pub has_directional: bool,
}

impl LightRules {
    pub const fn new(newest: u32) -> Self {
        Self { newest, wide: true, atlases: false, has_directional: false }
    }
}
