# maptools-collision-world: collision to walk on

Crate `ed-maptools`, module `collision_world`. The collision of the open maps in one place, for the first person mode, display groups, Assign Collision Below
and the Cutscene Editor. It has no window and no commands. C#: `FirstPersonTriangleTree`, `FirstPersonCapsule`, `FirstPersonCollisionSet`,
`FirstPersonController`, `FirstPersonCollisionReader`, `FirstPersonCollisionWorld`.

## Where

- `tree`: the triangles of one collision in a tree of boxes. `set`: many of them. Both answer rays and boxes.
- `capsule`: how deep a player is in collision, and the way out.
- `controller`: a player that walks, jumps, climbs steps, slides along walls and flies. 60 steps a second.
- `reader`: where the collision files of each game are, and their triangles with materials.
- `world`: `CollisionWorld`, a part of the project.

## For other packages

- `build(cx)` brings the collision of the open maps up to date and gives it. Call it in a task, since the first time it reads all collision files. It keeps
  what didn't change, so call it whenever something starts to use it. The result never changes, so it can be used without the lock of the project.
- `is_out_of_date(project)` tells about other maps, settings and edited collision, but not about parts that were moved, as in C#.
- `ray_cast` gives the mesh with its map and part. A project without `CollisionWorld` hasn't built it yet.
- `Controller::update` takes the time of a frame. `shown_feet` is where to draw it.
- `read_asset`, `MapBinder` and `triangles_of` read collision without an open map, as the Cutscene Editor needs.

## Different on purpose

- Files are read on all processors, and a build that is asked for while another one runs waits for it. C# gives the old collision in the meantime.
- C# is told of each change by its editors. Here the state of the last build is compared with the present one, so nothing can be forgotten.
- The part of a mesh is its object, not only its name, as two parts can have one name.
- Assets of The Duskbloods that can't be read are left out with a line in the log.

## Compared with C#

Generator: `parity-app/Generators/MaptoolsCollisionWorld.cs`: 6 made worlds with stairs, ramps, walls, slides and loose triangles. 250 rays, 200 capsules, 100
places to stand and 9 walks of 800 steps in each, and the triangles of 30 collision files of 10 games, are the same to the last bit. What an open map
gives is tested without C#.

39 mistakes were made on purpose, and the tests found all but nine. The nine: the smallest radius, a normal that is turned up, a ray that has no length, the
fall speed in the reach of a step, an edge above a step while walking, the last look for room on a step, the pause after a jump (the speed upwards already
prevents another one), the place of a shape in another shape (no test file has such a shape at another place) and edited collision that is only compared by
its presence. These lines are as in C#.

## To check with real files

This is for when the first person mode is there. Walk through a map of Elden Ring and one of Dark Souls: stairs, slopes and doors work as in the C# program.
