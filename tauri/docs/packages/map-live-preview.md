# Map lights, effects and animation

Open **Viewport Filters** in a map and enable **Display effects**. The list reports the SFX and wind regions, messages and asset sources near the camera. Narrow it to the selection, a distance or a source limit. Select a source by name or open its FX entry by number. Missing resources stay visible in the count.

The map, model and FX editors share the effect interpreter. A placed effect keeps its simulation across updates to other sources. It starts with 1.5 seconds of warm-up and advances on the map's clock. Pause keeps the particles and lets the camera move. Stop clears the draw list. Restart rebuilds it. Closing the view releases the simulations. Each map view owns its own playback state.

Asset sources use the inspector's parameter links, including the first relative ID and the dummy's reference pose. The map stage combines FX lights with placed lights from the BTL and the current map lighting controls. The animation tool attaches a clip to the selected character or object through the shared preview player. The preview changes the rendered instance and leaves the map and clip files alone.

## Verification

- The Rust fixtures cover clock changes and two sources in an Elden Ring map. They exercise rendering with software Vulkan, the unmatched FX ID, limiting the results and releasing the view.
- The Chromium workflow in `ui/e2e/map-visibility.spec.ts` opens the map, starts the effect player, selects the torch, pauses, filters, stops, restarts and turns it off again.
- Check emitter placement, animation timing, texture availability and light falloff against the original editor with game assets. See G122 in the [manual checks](../PROGRESS/to-verify.md).
