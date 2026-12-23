//! What goes between the page and a viewport. The other end is `ui/src/lib/viewport/canvas`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Sent by the page once in each of its frames, if it has input or can take another picture
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FrameRequest {
    /// The canvas in pixels of the screen
    pub size: [u32; 2],
    /// The pictures the page can have taken when this is answered, counted from when it connected: those it has, and as
    /// many as may be on the way
    pub pictures: u32,
    /// The number of the last of `events`. Each picture says up to which one it shows
    pub input: u32,
    pub events: Vec<InputEvent>,
}

/// Places are in pixels of the screen from the top left of the canvas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum InputEvent {
    /// 0 is the left button, 1 the middle one, 2 the right one
    Down {
        button: u8,
        at: [f32; 2],
        modifiers: Modifiers,
    },
    Up {
        button: u8,
        at: [f32; 2],
        modifiers: Modifiers,
    },
    /// `by` is how far the mouse was moved, also when the pointer can't
    Move {
        at: [f32; 2],
        by: [f32; 2],
        modifiers: Modifiers,
    },
    /// The pointer left the canvas
    Leave,
    /// 1 is one step of the wheel, away from the user
    Wheel {
        steps: f32,
        at: [f32; 2],
        modifiers: Modifiers,
    },
    /// The key's place on the keyboard, such as `KeyW`
    KeyDown {
        code: String,
        modifiers: Modifiers,
    },
    KeyUp {
        code: String,
        modifiers: Modifiers,
    },
    /// The canvas lost the keyboard: all keys and buttons are up
    Blur,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// 4 bytes for each pixel
    Rgba = 0,
    /// See `Planes.wgsl`
    Planes = 1,
}

/// Where the camera stands, for labels that the page draws over the picture. In columns, as WGSL has them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub view: [f32; 16],
    pub projection: [f32; 16],
}

/// What comes before the pixels of a picture: 11 numbers and the camera, little endian
#[derive(Debug, Clone, PartialEq)]
pub struct Header {
    /// Counted up from 1 since the page connected
    pub number: u32,
    pub input: u32,
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
    /// Bytes from one row to the next. For planes that of the first one, and twice that of the others
    pub stride: u32,
    /// The view is at rest, and this is as good as it gets
    pub is_final: bool,
    /// Microseconds the processor took to draw it
    pub draw_time: u32,
    /// Microseconds from then until the pixels could be read
    pub wait_time: u32,
    pub camera: Camera,
}

impl Header {
    pub const SIZE: usize = (11 + 32) * 4;

    pub fn to_bytes(&self) -> Vec<u8> {
        let numbers = [
            Self::SIZE as u32,
            self.number,
            self.input,
            self.width,
            self.height,
            self.format as u32,
            self.stride,
            u32::from(self.is_final),
            self.draw_time,
            self.wait_time,
            0,
        ];
        let numbers = numbers.iter().flat_map(|number| number.to_le_bytes());
        let camera = self.camera.view.iter().chain(&self.camera.projection).flat_map(|number| number.to_le_bytes());
        numbers.chain(camera).collect()
    }
}
