use sb_io::Vector2;

/// Where a viewport is, in pixels. The corner is relative to whatever [`Input::pointer`](super::Input::pointer) is
/// relative to: C# uses the window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ViewportRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl ViewportRect {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self { x, y, width, height }
    }

    /// Whether the viewport has the mouse, which every tool asks first. C#: `MouseInViewport`.
    pub fn has_pointer(&self, pointer: Vector2) -> bool {
        let inside = |at: f32, start: i32, size: i32| {
            let at = i64::from(at as i32);
            at >= i64::from(start) && at < i64::from(start) + i64::from(size)
        };
        inside(pointer.x, self.x, self.width) && inside(pointer.y, self.y, self.height)
    }

    /// The same without rounding, which decides whether a drag starts.
    pub(super) fn contains(&self, pointer: Vector2) -> bool {
        let inside = |at: f32, start: i32, size: i32| at >= start as f32 && at < start.saturating_add(size) as f32;
        inside(pointer.x, self.x, self.width) && inside(pointer.y, self.y, self.height)
    }

    /// A viewport without a size counts as one pixel.
    pub(super) fn aspect_ratio(&self) -> f32 {
        self.width.max(1) as f32 / self.height.max(1) as f32
    }
}
