//! The time and the wind that animated materials move by, and which of their features are on.

use std::f32::consts::PI;
use std::ops::BitOr;
use std::time::{Duration, Instant};

use sb_io::Vector4;
use sb_settings::ViewportSettings;

/// The material features that can be switched off. The shaders read them every frame, so the bits are theirs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MaterialFeatures(u32);

impl MaterialFeatures {
    pub const NONE: Self = Self(0);
    pub const WIND: Self = Self(1);
    pub const VERTEX_ANIMATION: Self = Self(2);
    pub const SWAY: Self = Self(4);
    pub const BIRDS: Self = Self(8);
    pub const LAYER_BLENDING: Self = Self(16);
    pub const OVERLAYS: Self = Self(32);
    pub const MAGMA: Self = Self(64);
    pub const EMISSIVE: Self = Self(128);
    pub const UV_SCROLL: Self = Self(256);
    pub const UNLIT: Self = Self(512);
    pub const WATER: Self = Self(1024);
    pub const FUR: Self = Self(2048);

    /// The features that are on.
    ///
    /// Editor mode draws materials plainly whatever the settings say, but for layer blending and the kinds of surface.
    /// Without layer blending terrain shows only its base layer, and without the others sky, clouds, flames, water and fur
    /// draw as ordinary surfaces: both hide what the scene looks like.
    pub fn new(settings: &ViewportSettings, is_game: bool) -> Self {
        let always = [
            (settings.Viewport_Material_Layer_Blending, Self::LAYER_BLENDING),
            (settings.Viewport_Material_Unlit, Self::UNLIT),
            (settings.Viewport_Material_Water, Self::WATER),
            (settings.Viewport_Material_Fur, Self::FUR),
        ];
        let in_game = [
            (settings.Viewport_Material_Wind, Self::WIND),
            (settings.Viewport_Material_Vertex_Animation, Self::VERTEX_ANIMATION),
            (settings.Viewport_Material_Sway, Self::SWAY),
            (settings.Viewport_Material_Birds, Self::BIRDS),
            (settings.Viewport_Material_Overlays, Self::OVERLAYS),
            (settings.Viewport_Material_Magma, Self::MAGMA),
            (settings.Viewport_Material_Emissive, Self::EMISSIVE),
            (settings.Viewport_Material_UV_Scroll, Self::UV_SCROLL),
        ];
        let features = always.into_iter().chain(in_game.into_iter().filter(|_| is_game));
        features.filter(|(on, _)| *on).fold(Self::NONE, |all, (_, feature)| all | feature)
    }

    pub fn bits(self) -> u32 {
        self.0
    }
}

impl BitOr for MaterialFeatures {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// The time animated materials run on. All viewports share one, so that they stay in step. Pausing holds the materials on
/// their current frame rather than resetting them.
#[derive(Debug, Default)]
pub struct MaterialClock {
    /// While set, the time is this. Render snapshots draw every material at the same moment, so that they can be compared.
    pub fixed_time: Option<f32>,
    /// What had passed when the clock last stopped.
    passed: Duration,
    /// Set while the clock runs.
    since: Option<Instant>,
}

impl MaterialClock {
    /// In seconds.
    pub const WIND_PERIOD: f32 = 4.0;

    // The steady and wave parts of the wind at a strength of 1. The game gets these from its own wind sources, which aren't
    // in anything loaded here
    const WIND_STEADY_FORCE: f32 = 2.0;
    const WIND_WAVE_FORCE: f32 = 6.0;

    /// Seconds of animation at `now`. Ask once per frame: this is also what starts and stops the clock.
    ///
    /// It is paused in Editor mode, so that Game mode (`is_game`) picks the animation up where it was left.
    pub fn time(&mut self, now: Instant, settings: &ViewportSettings, is_game: bool) -> f32 {
        if let Some(time) = self.fixed_time {
            return time;
        }
        if let Some(since) = self.since {
            self.passed += now.saturating_duration_since(since);
        }
        self.since = (settings.Viewport_Enable_Material_Animation && is_game).then_some(now);
        self.passed.as_secs_f64() as f32
    }

    /// The one wind in the scene: in x and y the direction it blows in on the world's x and z, in z its steady force, in w
    /// the force of its waves.
    pub fn wind(settings: &ViewportSettings) -> Vector4 {
        let angle = settings.Viewport_Wind_Direction * PI / 180.0;
        let strength = settings.Viewport_Wind_Strength;
        Vector4::new(angle.sin(), angle.cos(), Self::WIND_STEADY_FORCE * strength, Self::WIND_WAVE_FORCE * strength)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_pauses_and_goes_on() {
        let mut settings = ViewportSettings::default();
        let mut clock = MaterialClock::default();
        let start = Instant::now();
        let at = |seconds: f32| start + Duration::from_secs_f32(seconds);

        assert_eq!(clock.time(at(0.0), &settings, true), 0.0);
        assert_eq!(clock.time(at(1.5), &settings, true), 1.5);
        // What passed until the frame that stops it counts, as with a stopwatch
        assert_eq!(clock.time(at(2.0), &settings, false), 2.0);
        assert_eq!(clock.time(at(7.0), &settings, false), 2.0);
        assert_eq!(clock.time(at(8.0), &settings, true), 2.0);
        assert_eq!(clock.time(at(8.5), &settings, true), 2.5);

        // A fixed time doesn't stop the clock
        clock.fixed_time = Some(100.0);
        assert_eq!(clock.time(at(9.0), &settings, true), 100.0);
        clock.fixed_time = None;
        assert_eq!(clock.time(at(9.5), &settings, true), 3.5);

        settings.Viewport_Enable_Material_Animation = false;
        assert_eq!(clock.time(at(10.0), &settings, true), 4.0);
        assert_eq!(clock.time(at(11.0), &settings, true), 4.0);
    }
}
