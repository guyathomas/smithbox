use super::*;

fn delta(a: &[u8], b: &[u8]) -> u8 {
    a[0].abs_diff(b[0]).max(a[1].abs_diff(b[1])).max(a[2].abs_diff(b[2]))
}

pub(super) fn stats(a: &str, b: &str, left: &SnapshotPixels, right: &SnapshotPixels, threshold: u8) -> Value {
    let width = left.width as usize;
    let height = left.height as usize;
    let mut max = 0;
    let mut changed = 0usize;
    let (mut x0, mut y0, mut x1, mut y1) = (width, height, 0, 0);
    for (i, (pa, pb)) in left.rgba.as_chunks::<4>().0.iter().zip(right.rgba.as_chunks::<4>().0.iter()).enumerate() {
        let d = delta(pa, pb);
        max = max.max(d);
        if d > threshold {
            changed += 1;
            let (x, y) = (i % width, i / width);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    let bounds = (changed > 0).then(|| json!({"x":x0,"y":y0,"width":x1-x0+1,"height":y1-y0+1}));
    json!({
        "a":a.trim(),"b":b.trim(),"layout":"top left: a; top right: b; bottom: changed pixels in red over a, darkened",
        "threshold":threshold,"changedPixels":changed,
        "changedPercent":(100_000.*changed as f64/(width*height)as f64).round_ties_even()/1000.,
        "maxChannelDelta":max,"changedBounds":bounds,"identical":max==0
    })
}

fn overlay(out: &mut [u8], src: &[u8]) {
    let alpha = src[3] as u32;
    for i in 0..3 {
        out[i] = ((src[i] as u32 * alpha + 32 * (255 - alpha) + 127) / 255) as u8;
    }
    out[3] = 255;
}

pub(super) fn sheet(left: &SnapshotPixels, right: &SnapshotPixels, threshold: u8, limit: usize) -> SnapshotPixels {
    let (width, height) = (left.width as usize, left.height as usize);
    fit::fit(2 * width, 2 * height, limit, |y, row| {
        let start = (y % height) * width * 4;
        let end = start + width * 4;
        let a = left.rgba[start..end].as_chunks::<4>().0.iter();
        let b = right.rgba[start..end].as_chunks::<4>().0.iter();
        let mut pixels = row.as_chunks_mut::<4>().0.iter_mut();
        if y < height {
            for (pixel, src) in pixels.zip(a.chain(b)) {
                overlay(pixel, src);
            }
        } else {
            for pixel in &mut pixels {
                pixel.copy_from_slice(&[32, 32, 32, 255]);
            }
            for (pixel, (pa, pb)) in row.as_chunks_mut::<4>().0.iter_mut().skip(width / 2).zip(a.zip(b)) {
                let d = delta(pa, pb);
                let colour =
                    if d > threshold { [128 + d / 2, 0, 0, 255] } else { [pa[0] / 4, pa[1] / 4, pa[2] / 4, 255] };
                pixel.copy_from_slice(&colour);
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compare_ignores_alpha_uses_strict_threshold_and_inclusive_bounds() {
        let left = SnapshotPixels { width: 3, height: 2, rgba: vec![0; 24] };
        let mut right = left.clone();
        right.rgba[3] = 255;
        assert_eq!(stats("x", "y", &left, &right, 0)["identical"], true);
        right.rgba[0] = 8;
        assert_eq!(stats("x", "y", &left, &right, 8)["identical"], false);
        right.rgba[9] = 9;
        right.rgba[18] = 255;
        let info = stats(" x ", "y", &left, &right, 8);
        assert_eq!(info["changedBounds"], json!({"x":1,"y":0,"width":2,"height":2}));
        assert_eq!(info["changedPercent"], 33.333);
        assert_eq!(info["maxChannelDelta"], 255);
        let image = sheet(&left, &right, 8, 64);
        assert_eq!(&image.rgba[60..64], &[132, 0, 0, 255]);
        assert_eq!(&image.rgba[80..84], &[255, 0, 0, 255]);
    }
}
