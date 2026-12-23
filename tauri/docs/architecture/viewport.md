# Architecture: viewport

Section 9 of [architecture.md](../architecture.md).

## 9. Viewport

The renderer map's option (c) is accepted: **wgpu renders offscreen in Rust, the page shows frames in a canvas**. It works on
every platform with any number of docked viewports under ordinary menus, and runs in tests without a screen. Rendering in the
page is out: WebKitGTK has no WebGPU (checked: `navigator.gpu` is missing), and WebGL 2 has no compute shaders or storage
buffers. A native surface behind a transparent page is the fallback, for a platform that fails the gate.

**Frames travel over a WebSocket on 127.0.0.1, not Tauri's IPC.** Median time for one frame to reach the page, real Tauri
3.0.0-alpha.7 window, two runs:

| | `invoke` | custom protocol | loopback HTTP | loopback WebSocket |
|---|---|---|---|---|
| 1080p YUV 4:2:0 (3.1 MB) | 27-43 ms | 32 ms | 18-19 ms | **10 ms** |
| 1080p RGBA (8.3 MB) | 82-83 ms | 64-65 ms | 50-90 ms | **29-61 ms** |
| 1440p RGBA (14.7 MB) | 114-177 ms | 165-170 ms | 133-134 ms | **53-67 ms** |

Conditions: WebKitGTK 2.52 under Xvfb without a GPU, a debug build, a busy 4-core machine, dummy frames (no rendering,
readback, conversion or drawing). Only the ranking is meant to carry over. **WebView2, which most users have, is not
measured**; its shared buffers are the next thing to try there if the socket is slow.

- The socket listens on a random port and accepts only the app's `Origin` and a token made at start-up, sent first.
- **WebView2 may refuse it.** Microsoft plans to turn on Chromium's Local Network Access checks in WebView2, which block a page
  from reaching 127.0.0.1 without a permission. So `app` makes the window with `.on_permission_request(..)` that allows the kind
  `Other` (what the unknown new kind arrives as) for the app's own page, and with `additional_browser_args`
  `--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,LocalNetworkAccessChecks,LocalNetworkAccessChecksWebSockets`
  (the first three are wry's defaults, which the call replaces). Both compile on alpha.7; neither has run on WebView2.
- **Fallback.** If the socket doesn't open, `FramePresenter` sends frames through the `bytes` command. Slower, but never blank.
- The page asks, Rust answers when the image differs; one request in flight per viewport. While moving: YUV and lower
  resolution. At rest: one full RGBA frame.
- Each frame has a header (viewport, number, size, format, camera matrices, flags) for labels and the compass drawn in the DOM.
- Every request names its project and viewport. `trait FramePresenter` hides the transport from `sb-render`.
- Camera, picking, gizmos and selection are in Rust. A gizmo drag moves temporary transforms and ends in one edit (§5.1). The page
  sends raw input, joined per animation frame.
- The render thread owns the scene. It learns of changes from `Changes`, reads documents under a short shared lock, and keeps
  its own copies. Shaders are rewritten in WGSL with the names and constants of the GLSL (map-renderer §3).
- **Gate**, measured by `renderer-presenter` in wave 2 and by the user on real machines: 1080p, at least 45 fps while orbiting
  and at most 35 ms more latency than the C#. One run on WebView2 with
  `--enable-features=LocalNetworkAccessChecks,msWebViewAllowLocalNetworkAccessChecks`, to see that the permission
  works. `renderer-native-surface` is built only if a platform fails the gate.

