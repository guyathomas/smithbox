//! The image tools use ImageSharp's default bicubic filter, in premultiplied
//! RGBA. Filter one scanline at a time. Comparing two 4K images shouldn't
//! require building and then discarding an 8K contact sheet.
use super::SnapshotPixels;
use std::collections::VecDeque;

fn cubic(x: f64) -> f64 {
    let x = x.abs();
    if x < 1. {
        (1.5 * x - 2.5) * x * x + 1.
    } else if x < 2. {
        ((-0.5 * x + 2.5) * x - 4.) * x + 2.
    } else {
        0.
    }
}

struct Weights {
    first: usize,
    terms: Vec<f32>,
}

fn weights(size: usize, target: usize) -> Vec<Weights> {
    let ratio = size as f64 / target as f64;
    let scale = ratio.max(1.);
    (0..target)
        .map(|i| {
            let center = (i as f64 + 0.5) * ratio - 0.5;
            let first = (center - 2. * scale).ceil().max(0.) as usize;
            let last = ((center + 2. * scale).floor() as usize).min(size - 1);
            let mut terms = (first..=last).map(|j| cubic((j as f64 - center) / scale) as f32).collect::<Vec<_>>();
            let total = terms.iter().sum::<f32>();
            for v in &mut terms {
                *v /= total;
            }
            Weights { first, terms }
        })
        .collect()
}

type Pixel = [f32; 4];

fn horizontally(line: &[u8], x: &[Weights]) -> Vec<Pixel> {
    x.iter()
        .map(|kernel| {
            let pixels = line[kernel.first * 4..].as_chunks::<4>().0.iter();
            let mut p = [0.; 4];
            for (src, &weight) in pixels.zip(&kernel.terms) {
                let a = src[3] as f32 * weight;
                p[3] += a;
                for i in 0..3 {
                    p[i] += src[i] as f32 * a;
                }
            }
            p
        })
        .collect()
}

fn byte(x: f32) -> u8 {
    (x + 0.5) as u8
}

pub(super) fn fit(w: usize, h: usize, limit: usize, mut read: impl FnMut(usize, &mut [u8])) -> SnapshotPixels {
    let ratio = (limit as f64 / w.max(h) as f64).min(1.);
    let scaled = |n: usize| (ratio * n as f64).round_ties_even().max(1.) as usize;
    let (width, height) = (scaled(w), scaled(h));
    let mut rgba = vec![0; 4 * width * height];
    if ratio == 1. {
        for (y, row) in rgba.chunks_exact_mut(w * 4).enumerate() {
            read(y, row);
        }
    } else {
        let x = weights(w, width);
        let mut line = vec![0; 4 * w];
        let mut cache = VecDeque::<Vec<Pixel>>::new();
        let mut first = 0;
        for (kernel, row) in weights(h, height).iter().zip(rgba.chunks_exact_mut(4 * width)) {
            while first < kernel.first {
                cache.pop_front();
                first += 1;
            }
            while cache.len() < kernel.terms.len() {
                read(first + cache.len(), &mut line);
                cache.push_back(horizontally(&line, &x));
            }
            for (column, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let mut p = [0.; 4];
                for (line, &weight) in cache.iter().zip(&kernel.terms) {
                    for (v, src) in p.iter_mut().zip(line[column]) {
                        *v += weight * src;
                    }
                }
                if p[3] > 0. {
                    for i in 0..3 {
                        pixel[i] = byte(p[i] / p[3]);
                    }
                    pixel[3] = byte(p[3]);
                }
            }
        }
    }
    SnapshotPixels { width: width as u32, height: height as u32, rgba }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fit_never_enlarges_and_keeps_transparent_colours_out_of_opaque_ones() {
        let same = fit(1, 2, 768, |i, out| out.fill(i as u8));
        assert_eq!((same.width, same.height), (1, 2));
        assert_eq!(same.rgba, [0, 0, 0, 0, 1, 1, 1, 1]);
        let small = fit(2, 1, 1, |_, out| out.copy_from_slice(&[240, 255, 2, 0, 34, 45, 56, 255]));
        assert_eq!(small.rgba, [34, 45, 56, 128]);
        let tiny = fit(101, 225, 64, |_, out| out.fill(255));
        assert_eq!((tiny.width, tiny.height), (29, 64));
        assert!(tiny.rgba.iter().all(|&v| v == 255));
    }
}
