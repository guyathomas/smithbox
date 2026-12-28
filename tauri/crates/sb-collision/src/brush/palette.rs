//! The common Map and Model material swatch. The last two digits select
//! a surface. Its property changes saturation and brightness, not the hue.

/// Bytes for the overlay and legend, with the same truncation as ColorHelper.
pub fn material_color(material: u32) -> [u8; 3] {
    let surface = material % 100;
    let property = (material / 100) % 6;
    let hue = (0.08 + surface as f32 * 0.618_034) % 1.;
    let sat = if property == 0 { 0.75 } else { 0.45 + 0.08 * (property % 3) as f32 };
    let v = if property == 0 { 0.95 } else { 0.7 + 0.1 * (property % 2) as f32 };
    let i = (hue * 6.).floor();
    let f = hue * 6. - i;
    let p = v * (1. - sat);
    let q = v * (1. - f * sat);
    let t = v * (1. - (1. - f) * sat);
    let rgb = match i as usize % 6 {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    };
    rgb.map(|v| (v * 255.) as u8)
}

#[test]
fn surfaces_keep_their_hue_but_variants_change_the_shade() {
    assert_eq!(material_color(0), [242, 147, 60]);
    assert_eq!(material_color(100), [204, 147, 95]);
    for surface in 0..100 {
        assert_ne!(material_color(surface), material_color(surface + 100));
        assert_eq!(material_color(surface), material_color(surface + 600));
    }
}
