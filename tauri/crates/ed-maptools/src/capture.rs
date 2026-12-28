pub use ed_map::scene::capture::{current, release, take};

/// A brush cursor with three great circles and an independently transparent filled
/// sphere. Tool colours are in byte units, like their map settings.
pub fn sphere(
    overlay: &mut ed_map::scene::Overlay,
    centre: sb_io::Vector3,
    radius: f32,
    color: sb_settings::Vector3,
    opacity: f32,
) {
    use sb_io::Vector3;
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    if radius <= 0. || !radius.is_finite() {
        return;
    }
    let wire = [color.x as u8, color.y as u8, color.z as u8, 255];
    let fill = [wire[0], wire[1], wire[2], (opacity.clamp(0., 100.) * 255. / 100.) as u8];
    const SIDES: usize = 24;
    const RINGS: usize = 10;
    let around = |i: usize| (TAU * i as f32 / SIDES as f32).sin_cos();
    let at = |i: usize, j: usize| {
        let (u, v) = around(i);
        let (y, r) = (PI * j as f32 / RINGS as f32 - FRAC_PI_2).sin_cos();
        centre + Vector3::new(r * v, y, r * u) * radius
    };
    for i in 0..SIDES {
        let (x, y) = around(i);
        let (u, v) = around(i + 1);
        for (a, b) in
            [(Vector3::UNIT_X, Vector3::UNIT_Y), (Vector3::UNIT_X, Vector3::UNIT_Z), (Vector3::UNIT_Y, Vector3::UNIT_Z)]
        {
            overlay.lines.push((centre + (a * x + b * y) * radius, centre + (a * u + b * v) * radius, wire));
        }
        if fill[3] == 0 {
            continue;
        }
        for j in 0..RINGS {
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            if j > 0 {
                overlay.triangles.push(([a, c, b], fill));
            }
            if j + 1 < RINGS {
                overlay.triangles.push(([a, d, c], fill));
            }
        }
    }
}
