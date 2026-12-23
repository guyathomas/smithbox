const names = [
  'Debug',
  'Editor',
  'MapPiece',
  'Collision',
  'Character',
  'Object',
  'Navmesh',
  'Region',
  'Light',
  'SpeedTree',
  'AutoInvade',
  'Meshes',
  'Dummies',
  'Nodes',
  'LightProbe',
  'ConnectCollision',
  'ObjectCollision',
  'Grass',
  'EdgePoint',
  'DummyEnemy',
  'DummyAsset',
  'Wall',
  'MultiPlayerWall',
  'NavVolume',
  'MapLimit',
  'FogVolume',
]

/** `RenderFilter.cs`: what the viewport can show or hide. Each is one bit, in this order. The last is all of them. */
export const filters: Record<string, number> = {
  ...Object.fromEntries(names.map((name, at) => [name, 1 << at])),
  All: 0xfffffff,
}

export const hasFilter = (value: number, bits: number) => (value & bits) === bits
export const withFilter = (value: number, bits: number, on: boolean) => (on ? value | bits : value & ~bits)
