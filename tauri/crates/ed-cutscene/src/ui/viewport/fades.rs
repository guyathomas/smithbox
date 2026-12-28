//! Screen fades in the Cutscene Editor are drawn over the frame, below
//! its controls. A fade holds its final color until a later fade begins.
use crate::ui::scene::Scene;
use sb_scripts::mqb::{Event, ParameterValue};

#[derive(Debug, Clone, Copy)]
struct Fade {
    start: f32,
    duration: f32,
    from: [f32; 4],
    to: [f32; 4],
}

fn color(event: &Event, key: &str) -> [f32; 4] {
    let value = event.parameters.iter().find(|p| p.name.eq_ignore_ascii_case(key)).map(|p| &p.value);
    let argb = match value {
        Some(ParameterValue::Int(v)) => *v as u32,
        Some(ParameterValue::UInt(v)) => *v,
        _ => 0,
    };
    let [a, r, g, b] = argb.to_be_bytes();
    [r, g, b, a].map(|v| v as f32 / 255.)
}
impl Fade {
    fn of(event: &Event, kind: i32) -> Option<Self> {
        let (from, to) = match kind {
            15 | 16 => {
                let mut from = color(event, "fadeCol");
                let mut to = from;
                from[3] = if kind == 15 { 1. } else { 0. };
                to[3] = 1. - from[3];
                (from, to)
            }
            17 => (color(event, "beginFadeCol"), color(event, "endFadeCol")),
            _ => return None,
        };
        Some(Self { start: event.start_frame as f32, duration: event.duration.max(1) as f32, from, to })
    }
    fn sample(&self, frame: f32) -> Option<[f32; 4]> {
        let t = ((frame - self.start) / self.duration).clamp(0., 1.);
        let rgba = std::array::from_fn(|i| self.from[i] * (1. - t) + self.to[i] * t);
        (rgba[3] > 0.001).then_some(rgba)
    }
}

#[derive(Default)]
pub(super) struct Fades(Vec<Fade>);
impl Fades {
    pub fn of(scene: &Scene<'_>) -> Self {
        Self::read(scene.cut.events().filter_map(|event| {
            let resource = scene.content.resource_of(event)?;
            Some((&event.data, resource.kind()))
        }))
    }
    pub fn read<'a>(events: impl Iterator<Item = (&'a Event, i32)>) -> Self {
        let mut fades = events.filter_map(|(event, kind)| Fade::of(event, kind)).collect::<Vec<_>>();
        // Stable order makes the last event win a tie across timelines.
        fades.sort_by(|a, b| a.start.total_cmp(&b.start));
        Self(fades)
    }
    pub fn at(&self, frame: f32) -> Option<[f32; 4]> {
        let i = self.0.partition_point(|fade| fade.start <= frame);
        self.0.get(i.checked_sub(1)?)?.sample(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_scripts::mqb::Parameter;

    fn color(name: &str, value: ParameterValue) -> Parameter {
        Parameter { name: name.into(), member_count: 1, value, sequences: vec![] }
    }
    #[test]
    fn fade_holds_until_replaced_and_a_zero_duration_takes_one_frame() {
        let mut event = Event {
            start_frame: 5,
            duration: 10,
            parameters: vec![color("FadeCOL", ParameterValue::Int(0xffff0000u32 as i32))],
            ..Default::default()
        };
        let mut fades = Fades(vec![Fade::of(&event, 16).unwrap()]);
        event.start_frame = 19;
        event.duration = 0;
        fades.0.push(Fade::of(&event, 15).unwrap());
        assert_eq!(fades.at(4.), None);
        assert_eq!(fades.at(5.), None);
        assert_eq!(fades.at(10.), Some([1., 0., 0., 0.5]));
        assert_eq!(fades.at(18.), Some([1., 0., 0., 1.]));
        assert_eq!(fades.at(19.5), Some([1., 0., 0., 0.5]));
        assert_eq!(fades.at(20.), None);
    }

    #[test]
    fn last_color_transition_wins_and_interpolates_argb() {
        let event = Event {
            duration: 2,
            parameters: vec![
                color("beginFadeCol", ParameterValue::UInt(0xff0000ff)),
                color("endFadeCol", ParameterValue::UInt(0x0000ff00)),
            ],
            ..Default::default()
        };
        let fades = Fades(vec![Fade::of(&event, 16).unwrap(), Fade::of(&event, 17).unwrap()]);
        assert_eq!(fades.at(1.), Some([0., 0.5, 0.5, 0.5]));
        assert_eq!(fades.at(3.), None);
    }
}
