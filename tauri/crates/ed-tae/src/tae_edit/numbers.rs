//! Numbers and times as .NET reads and prints them.

use sb_scripts::tae::{Event, ParamValue};

/// Events have their times in seconds, at 30 frames to the second in every game.
pub const FRAME_DURATION: f32 = 1.0 / 30.0;

/// `double.TryParse` with `NumberStyles.Float`.
pub fn parse_number(text: &str) -> Option<f64> {
    let text = text.trim();
    // Rust takes it for infinity
    let is_inf = text.trim_start_matches(['+', '-']).eq_ignore_ascii_case("inf");
    (!is_inf).then(|| text.parse().ok()).flatten()
}

/// `float.TryParse`
pub fn parse_float(text: &str) -> Option<f32> {
    parse_number(text)?;
    text.trim().parse().ok()
}

pub fn float_text(value: f32) -> String {
    ParamValue::F32(value).to_string()
}

pub fn number_text(value: f64) -> String {
    ParamValue::F64(value).to_string()
}

/// `1.5 (45f)`
pub fn time_text(time: f32) -> String {
    // The frames are a float, and are rounded as a double, halves to even
    let frames = f64::from(time / FRAME_DURATION);
    let rounded = (frames * 100.0).round_ties_even() / 100.0;
    format!("{} ({}f)", float_text(time), number_text(if rounded.is_finite() { rounded } else { frames }))
}

/// A time as the properties show it: `0.43333334 (13f)`. Frames that aren't whole have two decimals.
pub fn frame_text(time: f32) -> String {
    frame_text_at(time, FRAME_DURATION)
}
pub(crate) fn frame_text_at(time: f32, frame: f32) -> String {
    let frames = time / frame;
    let whole = frames.round_ties_even();
    let shown = if (frames - whole).abs() < 0.001 { whole } else { (frames * 100.0).round_ties_even() / 100.0 };
    format!("{} ({}f)", float_text(time), float_text(shown))
}

/// The end of an event. `to_end` is the word for one that lasts to the end of the animation. A later time is a real one.
pub fn end_text(event: &Event, to_end: &str) -> String {
    end_text_at(event, to_end, FRAME_DURATION)
}
pub(crate) fn end_text_at(event: &Event, to_end: &str, frame: f32) -> String {
    match event.is_infinite_end() {
        true => format!("{} ({to_end})", float_text(event.end_time)),
        false => frame_text_at(event.end_time, frame),
    }
}

/// Seconds (`0.5`) or frames (`15f`). What is in brackets doesn't count, so that what [`frame_text`] gives can be edited.
pub fn parse_time(text: &str) -> Option<f32> {
    parse_time_at(text, FRAME_DURATION)
}
pub(crate) fn parse_time_at(text: &str, frame: f32) -> Option<f32> {
    let text = text.split('(').next().unwrap_or_default().trim();
    match text.strip_suffix(['f', 'F']) {
        Some(frames) => Some(parse_float(frames)? * frame),
        None => parse_float(text),
    }
}

/// `0.###`, for which .NET takes the first seven digits of a float.
pub fn short_time_text(time: f32) -> String {
    let digits = format!("{:.6e}", time.abs());
    let digits = digits.split_once('e').and_then(|(digits, power)| {
        Some((digits.replace('.', "").parse::<u64>().ok()?, 6 - power.parse::<i32>().ok()?))
    });
    let Some((digits, decimals)) = digits else { return float_text(time) };
    let sign = if time.is_sign_negative() { "-" } else { "" };
    if decimals <= 0 {
        return format!("{sign}{digits}{}", "0".repeat(decimals.unsigned_abs() as usize));
    }
    let thousandths = match 10_u64.checked_pow(decimals.abs_diff(3)) {
        Some(power) if decimals > 3 => (digits + power / 2) / power,
        Some(power) => digits * power,
        None => 0,
    };
    let text = format!("{sign}{}.{:03}", thousandths / 1000, thousandths % 1000);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// `None` for what isn't one number.
pub(crate) fn to_number(value: &ParamValue) -> Option<f64> {
    Some(match value {
        ParamValue::U8(value) => f64::from(*value),
        ParamValue::S8(value) => f64::from(*value),
        ParamValue::U16(value) => f64::from(*value),
        ParamValue::S16(value) => f64::from(*value),
        ParamValue::U32(value) => f64::from(*value),
        ParamValue::S32(value) => f64::from(*value),
        ParamValue::U64(value) => *value as f64,
        ParamValue::S64(value) => *value as f64,
        ParamValue::F32(value) => f64::from(*value),
        ParamValue::F64(value) => *value,
        ParamValue::B(_) | ParamValue::F32Grad(_) | ParamValue::Aob(_) => return None,
    })
}

/// In the type of the value it came from. Whole types round, halves away from zero. `None` when it is out of range.
pub(super) fn from_number(number: f64, like: &ParamValue) -> Option<ParamValue> {
    let whole = |least: f64, most: f64| Some(number.round()).filter(|rounded| (least..=most).contains(rounded));
    macro_rules! whole {
        ($kind:ident, $type:ty) => {
            ParamValue::$kind(whole(f64::from(<$type>::MIN), f64::from(<$type>::MAX))? as $type)
        };
    }
    Some(match like {
        ParamValue::U8(_) => whole!(U8, u8),
        ParamValue::S8(_) => whole!(S8, i8),
        ParamValue::U16(_) => whole!(U16, u16),
        ParamValue::S16(_) => whole!(S16, i16),
        ParamValue::U32(_) => whole!(U32, u32),
        ParamValue::S32(_) => whole!(S32, i32),
        // The edges of these can't be told apart
        ParamValue::U64(_) => ParamValue::U64(whole(0.0, 1.8e19)? as u64),
        ParamValue::S64(_) => ParamValue::S64(whole(-9.2e18, 9.2e18)? as i64),
        ParamValue::F32(_) => {
            let range = f64::from(f32::MIN)..=f64::from(f32::MAX);
            ParamValue::F32(range.contains(&number).then_some(number as f32)?)
        }
        ParamValue::F64(_) => ParamValue::F64(number),
        ParamValue::B(_) | ParamValue::F32Grad(_) | ParamValue::Aob(_) => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_as_in_dotnet() {
        assert_eq!(parse_number(" 1.5 "), Some(1.5));
        assert_eq!(parse_number("-.5e1"), Some(-5.0));
        assert_eq!(parse_number("Infinity"), Some(f64::INFINITY));
        for text in ["", " ", "inf", "-INF", "1,5", "0x10", "1e", "true"] {
            assert_eq!(parse_number(text), None, "{text}");
        }
        assert_eq!(parse_float("0.1"), Some(0.1));
    }

    #[test]
    fn times_are_printed_with_their_frames() {
        assert_eq!(frame_text_at(0.5, 1. / 60.), "0.5 (30f)");
        assert_eq!(parse_time_at("30f", 1. / 60.), Some(0.5));
        assert_eq!(time_text(1.5), "1.5 (45f)");
        assert_eq!(time_text(0.1), "0.1 (3f)");
        assert_eq!(time_text(0.05), "0.05 (1.5f)");
        assert_eq!(short_time_text(1.23456), "1.235");
        assert_eq!(short_time_text(2.0), "2");
    }

    #[test]
    fn times_are_typed_as_seconds_or_frames() {
        assert_eq!([frame_text(0.433_333_34), frame_text(0.05)], ["0.43333334 (13f)", "0.05 (1.5f)"]);
        assert_eq!(parse_time("0.5 (13f)"), Some(0.5));
        assert_eq!(parse_time(" 15F "), Some(0.5));
        assert_eq!([parse_time("f"), parse_time("(3f)"), parse_time("a")], [None, None, None]);
        let endless = Event::new(0.0, Event::INFINITE_END, 0, 0, Vec::new());
        assert_eq!(end_text(&endless, "to the end"), "100 (to the end)");
    }

    /// `parity-app/Generators/ScriptTaeEdit.cs` makes the fixture.
    #[test]
    fn times_are_printed_as_in_csharp() {
        let fixture = include_str!("../../tests/fixtures/tae_edit/values.json");
        let fixture: serde_json::Value = serde_json::from_str(fixture).unwrap();
        let times: Vec<String> = serde_json::from_value(fixture["Times"].clone()).unwrap();
        for line in &times {
            let time = parse_float(line.split('|').next().unwrap()).unwrap();
            assert_eq!(format!("{}|{}|{}", float_text(time), time_text(time), short_time_text(time)), *line);
        }
        assert_eq!(times.len(), 12);
    }
}
