//! Intervals are half-open in MQB. A zero-length event owns its
//! starting frame, and a resource without events stays visible.
use crate::core::Event;
use std::{ops::Range, sync::Arc, time::Instant};

#[derive(Debug, Clone, Default)]
pub(super) struct Visibility {
    spans: Vec<Range<f32>>,
}
impl<'a> FromIterator<&'a Arc<Event>> for Visibility {
    fn from_iter<I: IntoIterator<Item = &'a Arc<Event>>>(iter: I) -> Self {
        let spans = iter
            .into_iter()
            .map(|event| {
                let start = event.data.start_frame as f32;
                start..start + event.data.duration.max(1) as f32
            })
            .collect();
        Self { spans }
    }
}
impl Visibility {
    pub fn at(&self, frame: f32) -> bool {
        self.spans.is_empty() || self.spans.iter().any(|s| s.contains(&frame))
    }
}

/// The timeline controls seeking, cut transitions and playback options.
/// The render thread samples a fractional frame every time it draws,
/// independently of how often the timeline is repainted.
#[derive(Clone, Debug)]
pub(super) struct Clock {
    frame: f32,
    at: Instant,
    rate: f32,
    last: f32,
    repeat: bool,
}
impl Default for Clock {
    fn default() -> Self {
        Self::still(0.)
    }
}
impl Clock {
    pub fn still(frame: f32) -> Self {
        Self { frame, at: Instant::now(), rate: 0., last: frame, repeat: false }
    }
    pub fn new(frame: f32, frames: i32, fps: f32, speed: f32, repeat: bool) -> Self {
        let last = frames.saturating_sub(1).max(0) as f32;
        let frame = if frame.is_finite() { frame.clamp(0., last) } else { 0. };
        let rate = fps * speed;
        let rate = if last > 0. && rate.is_finite() { rate.max(0.) } else { 0. };
        Self { frame, at: Instant::now(), rate, last, repeat }
    }
    pub fn sample(&self, now: Instant) -> (f32, bool) {
        let elapsed = now.saturating_duration_since(self.at).as_secs_f32();
        let frame = self.frame + self.rate * elapsed;
        if self.rate == 0. || !frame.is_finite() {
            (self.frame, false)
        } else if self.repeat && frame > self.last {
            (frame % self.last, true)
        } else {
            (frame.min(self.last), frame <= self.last)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn playback_wraps_the_frame_but_stops_for_a_cut_transition() {
        let mut clock = Clock::new(2., 11, 30., 0.5, false);
        let later = |ms| clock.at + Duration::from_millis(ms);
        assert_eq!(clock.sample(later(500)), (9.5, true));
        assert_eq!(clock.sample(later(1000)), (10., false));
        clock.repeat = true;
        assert_eq!(clock.sample(later(1000)), (7., true));
        let still = Clock::new(17., 1, 30., 1., true);
        assert_eq!(still.sample(later(1000)), (0., false));
    }
    #[test]
    fn a_gap_after_an_event_and_before_another_hides_its_actor() {
        let spans = Visibility { spans: vec![1.0..2.0, 4.0..7.0] };
        assert!(Visibility::default().at(12.));
        assert!(!spans.at(0.));
        assert!(spans.at(1.5));
        assert!(!spans.at(2.));
        assert!(spans.at(4.));
        assert!(!spans.at(7.));
    }
}
