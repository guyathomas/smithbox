import type { IconName } from '$lib/kit'
import type { Settings } from '../../../bindings/sb-settings/settings'

const [DS2S, SDT, ER, AC6, DS2, NR, DB_NT, DB] = [4, 7, 8, 9, 10, 15, 16, 17]
/** The games that have assets in place of objects. */
const newer = [ER, AC6, NR, DB_NT, DB]

/** For `settingsOf`, which needs them all. */
export const filterKeys = [
  'MapEditor_BasicFilter_MapPiece',
  'MapEditor_BasicFilter_Object',
  'MapEditor_BasicFilter_Character',
  'MapEditor_BasicFilter_DummyEnemy',
  'MapEditor_BasicFilter_DummyAsset',
  'MapEditor_BasicFilter_Region',
  'MapEditor_BasicFilter_Light',
  'MapEditor_BasicFilter_Collision',
  'MapEditor_BasicFilter_ConnectCollision',
  'MapEditor_BasicFilter_ObjectCollision',
  'MapEditor_BasicFilter_Grass',
  'MapEditor_BasicFilter_EdgePoint',
  'MapEditor_BasicFilter_Wall',
  'MapEditor_BasicFilter_SpeedTree',
  'MapEditor_BasicFilter_InvasionPoint',
  'MapEditor_BasicFilter_MultiPlayerWall',
  'MapEditor_BasicFilter_MapLimit',
  'MapEditor_BasicFilter_FogVolume',
] as const satisfies readonly (keyof Settings)[]

export interface Filter {
  key: (typeof filterKeys)[number]
  icon: IconName
  /** The key of its name. The one of its explanation is `<name>_TT` instead of `<name>_Title`. */
  name: string
}

type Short<Key> = Key extends `MapEditor_BasicFilter_${infer Name}` ? Name : never

/** What a viewport can show of the maps of a game (`BasicFilters.cs`). */
export function filtersOf(game: number | undefined): Filter[] {
  const hasAny = (...games: number[]) => game !== undefined && games.includes(game)
  const thing = hasAny(...newer) ? 'Asset' : 'Object'
  const filter = (key: Short<Filter['key']>, icon: IconName, name: string, isThere = true): Filter[] =>
    isThere ? [{ key: `MapEditor_BasicFilter_${key}`, icon, name: `MAP_Filters_${name}` }] : []
  return [
    ...filter('MapPiece', 'University', 'Map_Pieces'),
    ...filter('Object', 'Cubes', `${thing}s`),
    ...filter('Character', 'Users', 'Characters'),
    ...filter('DummyEnemy', 'Child', 'Dummy_Enemies', !hasAny(DS2, DS2S)),
    ...filter('DummyAsset', 'Cube', `Dummy_${thing}s`, !hasAny(DS2, DS2S)),
    ...filter('Region', 'Diaspora', 'Regions'),
    ...filter('Light', 'LightbulbO', 'Lights'),
    ...filter('Collision', 'Map', 'Collisions'),
    ...filter('ConnectCollision', 'MapO', 'Connect_Collisions'),
    ...filter('ObjectCollision', 'SocialHome', `${thing}_Collisions`),
    ...filter('Grass', 'GoogleWallet', 'Grass'),
    ...filter('EdgePoint', 'Hubzilla', 'Edge_Points', hasAny(SDT)),
    ...filter('Wall', 'Building', 'Walls', hasAny(SDT)),
    ...filter('SpeedTree', 'Tree', 'Speed_Trees'),
    ...filter('InvasionPoint', 'Globe', 'Invasion_Points', hasAny(ER)),
    ...filter('MultiPlayerWall', 'MapMarker', 'Multiplayer_Walls', hasAny(ER)),
    ...filter('MapLimit', 'MapMarker', 'Map_Limits', hasAny(AC6)),
    ...filter('FogVolume', 'Cloud', 'Fog_Volumes', hasAny(AC6, ER, NR)),
  ]
}
