//! Where the window is and how large (`WindowPlacement.cs`). The values are those of the C# program: physical pixels of
//! the content, without the title bar.

use std::sync::Arc;

use sb_contract::Host;
use sb_settings::Settings;
use tauri::{AppHandle, PhysicalPosition, PhysicalSize, WebviewWindow};

use crate::window::current;

/// How much of the top of the window has to be on a display, so that it can be grabbed.
const VISIBLE: (i32, i32) = (100, 50);
const SMALLEST: i32 = 200;
const FALLBACK: (i32, i32) = (1280, 720);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Area {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

/// A place that can be reached. The first display is the primary one.
fn sanitize(mut saved: Area, displays: &[Area]) -> Area {
    if saved.width < SMALLEST || saved.height < SMALLEST {
        tracing::warn!(
            "The saved window size of {}x{} is too small, so {}x{} is used.",
            saved.width,
            saved.height,
            FALLBACK.0,
            FALLBACK.1
        );
        (saved.width, saved.height) = FALLBACK;
    }
    let is_reachable = |display: &Area| {
        let end = |start: i32, length| start.saturating_add(length);
        let right = end(saved.x, saved.width).min(end(display.x, display.width));
        let bottom = end(saved.y, VISIBLE.1).min(end(display.y, display.height));
        right.saturating_sub(saved.x.max(display.x)) >= VISIBLE.0
            && bottom.saturating_sub(saved.y.max(display.y)) >= VISIBLE.1
    };
    let Some(primary) = displays.first() else { return saved };
    if displays.iter().any(is_reachable) {
        return saved;
    }
    tracing::warn!(
        "The saved window position ({}, {}) is not on any display, so the window was moved to the primary display.",
        saved.x,
        saved.y
    );
    let (width, height) = (saved.width.min(primary.width), saved.height.min(primary.height));
    Area { x: primary.x + (primary.width - width) / 2, y: primary.y + (primary.height - height) / 2, width, height }
}

/// Whether no window was ever put away. The place that the settings begin with is in the pixels of a display at 100%: on a
/// Mac's it is under the menu bar and half as large.
fn is_first(saved: Area) -> bool {
    let first = Settings::default().graphics;
    saved
        == Area {
            x: first.GFX_Display_X,
            y: first.GFX_Display_Y,
            width: first.GFX_Display_Width,
            height: first.GFX_Display_Height,
        }
}

/// Puts a window, which isn't shown yet, where the last one was.
pub fn apply(window: &WebviewWindow, host: &Host) -> tauri::Result<()> {
    let settings = host.shared.get::<Settings>();
    let graphics = &settings.graphics;
    let saved = Area {
        x: graphics.GFX_Display_X,
        y: graphics.GFX_Display_Y,
        width: graphics.GFX_Display_Width,
        height: graphics.GFX_Display_Height,
    };
    if cfg!(target_os = "macos") && is_first(saved) {
        return window.center();
    }
    let primary = window.primary_monitor()?;
    let all = window.available_monitors()?;
    let displays: Vec<_> = primary
        .iter()
        .chain(&all)
        .map(|monitor| {
            let area = monitor.work_area();
            Area {
                x: area.position.x,
                y: area.position.y,
                width: area.size.width as i32,
                height: area.size.height as i32,
            }
        })
        .collect();
    let area = sanitize(saved, &displays);

    let (inner, outer) = (window.inner_position()?, window.outer_position()?);
    window.set_position(PhysicalPosition::new(area.x - (inner.x - outer.x), area.y - (inner.y - outer.y)))?;
    // After it, as another display can have another scale
    window.set_size(PhysicalSize::new(area.width as u32, area.height as u32))
}

/// Keeps the place for the next start. A minimised window is far off every display, and a maximised one says nothing about
/// its place after it is restored.
pub fn remember(app: &AppHandle, host: &Arc<Host>) {
    let Some(window) = current(app) else { return };
    let is_normal = window.is_visible().unwrap_or(false)
        && !window.is_minimized().unwrap_or(true)
        && !window.is_maximized().unwrap_or(true)
        && !window.is_fullscreen().unwrap_or(true);
    if !is_normal {
        return;
    }
    let (Ok(position), Ok(size)) = (window.inner_position(), window.inner_size()) else { return };
    let now = (position.x, position.y, size.width as i32, size.height as i32);
    let settings = host.shared.get::<Settings>();
    let last = &settings.graphics;
    if now == (last.GFX_Display_X, last.GFX_Display_Y, last.GFX_Display_Width, last.GFX_Display_Height) {
        return;
    }
    host.shared.update(|settings: &mut Settings| {
        let last = &mut settings.graphics;
        (last.GFX_Display_X, last.GFX_Display_Y, last.GFX_Display_Width, last.GFX_Display_Height) = now;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: i32, y: i32, width: i32, height: i32) -> Area {
        Area { x, y, width, height }
    }

    #[test]
    fn the_place_the_settings_begin_with_is_known() {
        assert!(is_first(area(0, 23, 1920, 1057)));
        assert!(!is_first(area(0, 23, 1920, 1056)));
    }

    #[test]
    fn a_window_can_always_be_reached() {
        let displays = [area(0, 0, 1920, 1040), area(-1280, 0, 1280, 1024)];
        for reachable in [area(0, 23, 1920, 1057), area(-1200, 100, 800, 600), area(1820, 990, 800, 600)] {
            assert_eq!(sanitize(reachable, &displays), reachable);
        }
        let centred = area(560, 220, 800, 600);
        for lost in [
            area(-32000, -32000, 800, 600),
            area(1821, 0, 800, 600),
            area(0, 991, 800, 600),
            area(0, -1, 800, 600),
            area(i32::MAX, i32::MIN, 800, 600),
        ] {
            assert_eq!(sanitize(lost, &displays), centred, "{lost:?}");
        }
        assert_eq!(sanitize(area(5000, 0, 9000, 9000), &displays), displays[0]);
        assert_eq!(sanitize(area(10, 10, 0, 500), &displays), area(10, 10, 1280, 720));
        assert_eq!(sanitize(area(9999, 0, 800, 600), &[]), area(9999, 0, 800, 600));
    }
}
