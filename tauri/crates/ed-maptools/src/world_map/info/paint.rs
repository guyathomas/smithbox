//! Changes pixels of tiles that lie beside each other (`MapInfoTexBank.cs`). Points are in pixels, counted over all tiles: the
//! rows go up from tile to tile, so that `y` is negative.

use std::collections::{HashMap, VecDeque};

use super::tile::{InfoTile, Layer, SIZE};

/// The tiles of an area, by column and row.
pub struct Canvas {
    layer: Layer,
    tiles: HashMap<(i32, i32), (InfoTile, bool)>,
}

/// The tile that a pixel is in, and which of its pixels it is.
pub fn split(x: i32, y: i32) -> ((i32, i32), (usize, usize)) {
    let size = SIZE as i32;
    ((x.div_euclid(size), -y.div_euclid(size)), (x.rem_euclid(size) as usize, y.rem_euclid(size) as usize))
}

impl Canvas {
    /// The tiles are cheap to copy: they share their pixels until one of them changes.
    pub fn new(layer: Layer, tiles: impl IntoIterator<Item = InfoTile>) -> Self {
        Self { layer, tiles: tiles.into_iter().map(|tile| ((tile.x, tile.y), (tile, false))).collect() }
    }

    pub fn get(&self, x: i32, y: i32) -> Option<u8> {
        let (tile, (x, y)) = split(x, y);
        self.tiles.get(&tile)?.0.get(self.layer, x, y)
    }

    fn set(&mut self, x: i32, y: i32, value: u8) {
        let (tile, (x, y)) = split(x, y);
        if let Some((tile, is_changed)) = self.tiles.get_mut(&tile) {
            *is_changed |= tile.set(self.layer, x, y, value);
        }
    }

    fn disc(&mut self, (cx, cy): (f32, f32), radius: f32, value: u8) {
        let range = |center: f32| (center - radius).floor() as i32..=(center + radius).ceil() as i32;
        for y in range(cy) {
            for x in range(cx) {
                let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                if dx * dx + dy * dy <= radius * radius {
                    self.set(x, y, value);
                }
            }
        }
    }

    /// Discs so close to each other that they make a line.
    pub fn line(&mut self, from: (f32, f32), to: (f32, f32), radius: f32, value: u8) {
        let (across, down) = (to.0 - from.0, to.1 - from.1);
        let length = (across * across + down * down).sqrt();
        let steps = ((length / (radius * 0.5).max(0.5)).ceil() as i32).max(1);
        for step in 0..=steps {
            let t = step as f32 / steps as f32;
            self.disc((from.0 + across * t, from.1 + down * t), radius, value);
        }
    }

    /// Replaces the value of a pixel in all pixels that are joined to it and have the same.
    pub fn fill(&mut self, x: i32, y: i32, value: u8) {
        let Some(old) = self.get(x, y).filter(|old| *old != value) else { return };
        // A pixel that was filled has another value, so none comes twice
        let mut next = VecDeque::from([(x, y)]);
        self.set(x, y, value);
        while let Some((x, y)) = next.pop_front() {
            for (x, y) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                if self.get(x, y) == Some(old) {
                    self.set(x, y, value);
                    next.push_back((x, y));
                }
            }
        }
    }

    /// The tiles that have other pixels than before.
    pub fn changed(self) -> impl Iterator<Item = InfoTile> {
        self.tiles.into_values().filter(|(_, is_changed)| *is_changed).map(|(mut tile, _)| {
            tile.changed();
            tile
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_of_tiles_go_up() {
        assert_eq!(split(8 * 256, -10 * 256), ((8, 10), (0, 0)));
        assert_eq!(split(8 * 256 + 255, -10 * 256 + 255), ((8, 10), (255, 255)));
        assert_eq!(split(8 * 256 - 1, -10 * 256 - 1), ((7, 11), (255, 255)));
    }
}
