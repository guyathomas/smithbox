/** `RenderFilter.cs`: what the viewport can show or hide. Each is one bit, in this order. */
export const filters = [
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

export const hasFilter = (value: number, at: number) => (value & (1 << at)) !== 0
export const withFilter = (value: number, at: number, on: boolean) => (on ? value | (1 << at) : value & ~(1 << at))
