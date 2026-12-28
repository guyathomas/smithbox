# Dark Souls and Bloodborne map conversion

The legacy routes in [Map Port](maptools-port-core.md) use the game pair’s shipped material, sampler and collision mappings. They convert map pieces, objects and optional broken states, remap rigid node bindings and transform collision geometry into the target template. Dark Souls Remastered also needs strip expansion, node-space conversion and blend weights.

Collision model IDs are reserved against both target layers before either layer is built. Shared physics rows and named Havok references are resolved before writing. Unsupported source objects, missing textures, unmapped surfaces and omitted physics are reported for review.

The linked fixtures cover a Dark Souls III piece, its MATBIN, shader roles, surface filters and the physics templates for all three source games. Rust tests also inspect the converted meshes, materials, both collision layers, body placement, fixed and movable physics, object parameters and manifest allocation.
