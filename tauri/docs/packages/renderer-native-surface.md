# Frame delivery on physical graphics cards

The [delivery gate](../map-renderer.md#13-how-to-build-c) decides whether a platform needs a native surface. The current editor uses the canvas presenter. A software Vulkan run on Linux exercises the renderer and the transport. The decision for Windows still needs the measurements below on a representative physical PC.

## W13 on Windows

1. Download and unpack the `Smithbox-Frame-Speed` artifact from a manual run of `tauri.yml`. For a local build, run `pnpm build:e2e` in `tauri/ui` and then `cargo build --locked --release -p app --example frame_speed` in `tauri`. The local executable is `target/release/examples/frame_speed.exe`.
2. Use the same machine, display settings and power profile as the C# comparison. Close games and videos. Start a run from PowerShell in the unpacked folder. The following example selects DX12 and restores the previous backend setting when the window closes.

   ```powershell
   $previous = $env:WGPU_BACKEND
   try {
       $env:WGPU_BACKEND = 'dx12'
       Start-Process -FilePath .\Smithbox-Frame-Speed.exe -Wait
   } finally {
       $env:WGPU_BACKEND = $previous
   }
   ```

3. Enter the C# median in milliseconds if available. Leave the box empty otherwise. Select **Start** and keep the window visible and focused through the orbit, texture and socket tests. Switching to another window invalidates the run even if the scene stays visible. The benchmark turns 4,000 objects with 4,096,000 triangles. The full run tests 15 configurations.
4. When it finishes, try the pointer checks below. Save a copy of `Smithbox-Frame-Speed.txt` under a unique name before the next run overwrites it. The window displays the exact location, usually beside the executable, with the system temporary directory as fallback. The program updates the file after each step, so an interrupted run can still explain a problem.
5. Repeat with `'vulkan'` in place of `'dx12'`. Check the backend and physical device on each report's `Card` line. Keep both reports with the commit, driver, screen scale and C# reference timing. If the hardware cannot run one backend, record the error and use a machine supporting it for that measurement.

## Comparable input timing in C#

Use a local profiling build of the C# program in Release mode with the Vulkan viewport. Choose a loaded map with a similar draw and triangle count. Set the viewport to 1920 × 1080 physical pixels, use the same display refresh rate and drag continuously. Exclude loading and shader compilation.

Frame Speed uses the editor's transport and requests frames at the display refresh rate. It does not apply a saved editor frame limit. Set the display and the C# frame limit to 60 Hz and 60 fps respectively, or choose matching rates for the comparison. Record both settings with the report.

1. In `src/Smithbox.Program/Smithbox.cs`, immediately before the main loop, attach a handler to `_context.Window.MouseMove`. Append `Stopwatch.GetTimestamp()` to a per-frame list for each motion. Veldrid delivers these events in `Sdl2Window.PumpEvents` before `InputManager.Update`.
2. In `Renderer/Context/VulkanGraphicsContext.cs`, sample the same clock immediately after `_gd.SubmitCommands(mainWindowCommandList, fence)` and before `_gd.SwapBuffers()`. For each motion consumed by that frame, append `Stopwatch.GetElapsedTime(motion, submitted).TotalMilliseconds` to the timings. Clear the per-frame list after each submission. Keep the work in memory during the orbit.
3. Exclude the first 700 ms of motion. Measure at least three seconds of continuous turning, including all events combined in a frame once each. Sort the timings and take the middle value, averaging the two middle values for an even sample count. Record the duration, sample count, map, resolution, build and median. A frame interval, a GPU timer or an estimate from fps cannot supply this value.

The webview starts timing each simulated move when the viewport client receives it. Timing ends
when the first canvas submission covering that move returns. In C#, the frame limit can delay
the event pump before timing starts. The webview can wait for the next animation frame after
timing starts. Both numbers measure application handling through submission. They exclude monitor
scanout and cannot tell you the physical delay from mouse to screen.

The report shows median and nearest-rank p95, elapsed time and sample counts. Delivered fps counts
display frames containing a new view of the orbit. Several submissions in a display frame count once.
The benchmark checks the geometry upload, triangle count, picture sequence, resolution, format and
camera motion. A full-resolution picture at rest does not raise the moving rate.

The benchmark draws untextured stones in one indirect batch. It exercises frame delivery without
the full cost of map materials, labels, overlays and postprocessing. Check a representative map at
the same resolution before attributing a slowdown in the editor to the webview.

## Reading the report

The decision uses the editor's full-size **1080p, planes, 2 ahead** socket row. Other resolutions, raw RGBA, one frame ahead, command delivery, half scale and desynchronized canvas are diagnostic comparisons. The gate uses unrounded numbers.

| 1080p delivery | Meaning |
| --- | --- |
| pass | At least 45 delivered fps and a median delay at most 35 ms above the matching C# median. |
| fail | Below 45 fps, or more than 35 ms of added median delay. Confirm on the affected platform before implementing a native presenter there. |
| unverified | Follow the reason printed in the report. A qualifying frame rate still needs a C# timing for approval. |

Check that the report says `Window    desktop webview`. Only a full, focused desktop run in a release build on a physical discrete or integrated GPU can settle W13. The display must reach 45 Hz.

For external browser diagnostics, run `pnpm build:e2e` in `tauri/ui` and then `cargo run --locked -p app --example frame_speed -- --serve 1432` in `tauri`. Open the printed URL. This uses a local debug build, which accepts loopback browser connections. The downloaded release accepts only the desktop window.

If the stream breaks or the canvas cannot acquire or keep its drawing context, the report records an error for that orbit. If this affects the 1080p production row, restore the connection or graphics context and repeat the run.

- `Many textures in one draw` must say `right`. Resolve a texture indexing failure before interpreting the delivery result.
- A second WebView2 instance runs with local network access checks enabled. Check the socket line for the connection result and whether the browser requested permission. A blocked connection needs separate WebView2 investigation.
- Compare the texture table costs separately when deciding pool sizes. Keep the draw, card, paint and longest gap columns for diagnosing slow or uneven delivery.

## W20 pointer checks

After the benchmark, drag in the live scene with each mouse button and turn the wheel. Right drag should hide the pointer, turn at the same rate as left drag and return control on release. Compare responsiveness and motion consistency with C# at 100% display scaling and at another scale. Record any pointer jumps, lock loss, wheel differences or visible stalls with the scale and backend.
