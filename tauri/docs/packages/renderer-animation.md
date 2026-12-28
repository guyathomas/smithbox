# Animation playback and skinning

`sb-render/src/animation` follows `Renderer/Animation/ModelAnimator.cs`. The rig, pose and file readers from `ModelRig.cs` are shared with the clip and character editors in `sb-resources`. The animation controller accepts either loaded packages or an externally selected clip. It holds the playback clock, root movement and pose layers. Use `set_pose_layers` to apply the already evaluated timeline layers, or `set_layers` for layer times supplied in seconds.

`Skin` allocates the rigid or weighted transform ranges per instance. Keep it alive as long as its meshes are visible. Instances may share a rig and GPU vertex data while holding different poses. A `Follower` applies movement to parts such as clothing using each part's bind pose and names. The controller exposes node deltas and dummy transforms for markers and attachments.

## Checks

Run `cargo test --locked -p sb-render --test animation`. Checks include the C# pose fixture, reverse and forward playback at the boundaries, attachment movement, root offsets and a GPU readback of separate skinning ranges. Set `SMITHBOX_REQUIRE_GPU=1` to require a working graphics adapter. The integration review covered pose order, the clock and resource ownership.

`cargo test --locked -p sb-render --test animation_sessions` replays 240 steps recorded by `parity-app/Generators/RendererAnimation.cs` across four models. It compares the clock, root motion, layers, bone transforms and the movement of an attached outfit at each change. This test runs without a graphics adapter.

### Linux animation samples

The C# generators use the system math library. On x86-64, glibc 2.36 and 2.41 produced
the same inputs and different rounding in two matrix recordings. Linux must match one
complete recording per test. Switching between recordings during a run fails the comparison.
The other platforms retain their existing tolerances.

To regenerate, use a separate checkout for each math library. From `tauri`, run the .NET 10
generators separately in this order. Passing both names in one command runs them alphabetically.

```sh
dotnet run --project parity-app -c Release-linux -- RendererAnimationData
dotnet run --project parity-app -c Release-linux -- RendererAnimation
```

Keep the glibc 2.36 files
at `sb-resources/tests/fixtures/animation_data/poses.bin` and `sb-render/tests/fixtures/animation/sessions.bin`
under `tauri/crates`. Copy the corresponding glibc 2.41 outputs alongside them as
`poses.glibc241.bin` and `sessions.glibc241.bin`. Compare all remaining generated data
between checkouts before accepting any change. Run both the playback test above and
`cargo test --locked -p sb-resources --test animation_data poses_with_layers`.
