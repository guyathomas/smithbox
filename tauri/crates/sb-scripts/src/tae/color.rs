/// Each type has a colour of its own (`GetEventColor`). What the filter leaves out is darker and nearly grey.
pub fn event_color(event_type: i32, is_dull: bool) -> String {
    const GOLDEN_RATIO: f32 = 0.618_034;
    const SATURATION: f32 = 0.45;
    const VALUE: f32 = 0.55;
    let hue = (event_type as f32 * GOLDEN_RATIO % 1.0) * 6.0;
    let x = 1.0 - (hue % 2.0 - 1.0).abs();
    let rgb = match hue as i32 {
        0 => [1.0, x, 0.0],
        1 => [x, 1.0, 0.0],
        2 => [0.0, 1.0, x],
        3 => [0.0, x, 1.0],
        4 => [x, 0.0, 1.0],
        _ => [1.0, 0.0, x],
    };
    let mut color = rgb.map(|part: f32| (1.0 - SATURATION + part * SATURATION) * VALUE);
    if is_dull {
        let grey = color.iter().sum::<f32>() / 3.0;
        color = color.map(|part| (part + (grey - part) * 0.75) * 0.55);
    }
    let [r, g, b] = color.map(|part| (part.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

#[cfg(test)]
mod tests {
    use super::event_color;

    #[test]
    fn colors_are_told_apart_by_type() {
        assert_eq!(event_color(0, false), "#8c4d4d");
        assert_ne!(event_color(1, false), event_color(2, false));
        assert_ne!(event_color(1, false), event_color(1, true));
    }
}
