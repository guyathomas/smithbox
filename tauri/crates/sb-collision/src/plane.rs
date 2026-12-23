//! The plane that best fits points, which the Smooth brushes pull vertices towards.

use sb_io::Vector3;

/// The weighted least-squares plane through points: their weighted centre and its normal, along which they spread
/// least. None for fewer than three points, or for points on a line, which have no plane of their own.
pub fn fit_plane(points: &[(Vector3, f32)]) -> Option<(Vector3, Vector3)> {
    if points.len() < 3 {
        return None;
    }

    let [mut total, mut cx, mut cy, mut cz] = [0.0; 4];
    for &(p, weight) in points {
        total += f64::from(weight);
        // Rounded to single precision before they are added, as in C#
        cx += f64::from(p.x * weight);
        cy += f64::from(p.y * weight);
        cz += f64::from(p.z * weight);
    }
    if total <= 1e-9 {
        return None;
    }
    cx /= total;
    cy /= total;
    cz /= total;

    let [mut xx, mut xy, mut xz, mut yy, mut yz, mut zz] = [0.0; 6];
    for &(p, weight) in points {
        let (x, y, z) = (f64::from(p.x) - cx, f64::from(p.y) - cy, f64::from(p.z) - cz);
        let weight = f64::from(weight);
        xx += x * x * weight;
        xy += x * y * weight;
        xz += x * z * weight;
        yy += y * y * weight;
        yz += y * z * weight;
        zz += z * z * weight;
    }

    // The normal comes from the axis whose 2x2 minor of the covariance is largest
    let det_x = yy * zz - yz * yz;
    let det_y = xx * zz - xz * xz;
    let det_z = xx * yy - xy * xy;
    let max = max(det_x, max(det_y, det_z));
    let trace = xx + yy + zz;
    // Points on a line (or one point) leave every minor near zero
    if max <= 1e-12 * trace * trace || max <= 0.0 {
        return None;
    }

    let (x, y, z) = if max == det_x {
        (det_x, xz * yz - xy * zz, xy * yz - xz * yy)
    } else if max == det_y {
        (xz * yz - xy * zz, det_y, xy * xz - yz * xx)
    } else {
        (xy * yz - xz * yy, xy * xz - yz * xx, det_z)
    };
    let length = (x * x + y * y + z * z).sqrt();
    if length < 1e-12 {
        return None;
    }

    let vector = |x: f64, y: f64, z: f64| Vector3::new(x as f32, y as f32, z as f32);
    Some((vector(cx, cy, cz), vector(x / length, y / length, z / length)))
}

/// `Math.Max`, which is NaN when either value is.
fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || a > b {
        a
    } else {
        b
    }
}
