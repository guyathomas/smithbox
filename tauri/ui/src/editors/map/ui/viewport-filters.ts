import { hasText, t, type IconName } from '$lib/kit'
import type { Layer } from '../../../bindings/ed-maptools/collision'
import type { Settings } from '../../../bindings/sb-settings/settings'

const [DES, DS1, DS1R, DS2S, DS3, BB, SDT, ER, AC6, DS2, NR, DB_NT, DB] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 15, 16, 17]

/** The map's collision format determines the choices even before a map is loaded. */
export function supportedLayers(game: number | undefined): Layer[] {
  if (game === undefined) return []
  if ([ER, AC6, NR, DB_NT, DB].includes(game)) return ['Low', 'High', 'FallProtection']
  if ([DES, DS1, DS1R, DS2, DS2S, DS3, BB, SDT].includes(game)) return ['Low', 'High']
  return []
}

/** HavokCollisionBank.PrimaryCollisionType uses the first visible type in this order. */
const layers = [
  { layer: 'Low', key: 'MapEditor_Display_Low_Collision', value: 0 },
  { layer: 'High', key: 'MapEditor_Display_High_Collision', value: 1 },
  { layer: 'FallProtection', key: 'MapEditor_Display_FallProtection_Collision', value: 2 },
] as const

export function collisionChoices(supported: readonly Layer[], settings: Partial<Settings>) {
  const offered = layers.filter(({ layer }) => supported.includes(layer))
  // ed-map::havok_banks::visible_layers falls back to Low when a previous game's
  // settings select nothing here. Keep that visible layer on the next toggle.
  const fallback = offered.some(({ key }) => settings[key]) ? undefined : offered[0]
  const visible = (item: (typeof layers)[number]) => item === fallback || !!settings[item.key]
  return offered.map((item) => {
    const checked = visible(item)
    const primary = offered.find((other) => (other === item ? !checked : visible(other)))
    const change: Partial<Settings> | undefined = primary && {
      ...(fallback && { [fallback.key]: true }),
      [item.key]: !checked,
      CurrentHavokCollisionType: primary.value,
    }
    return { layer: item.layer, checked, change }
  })
}

const games: Record<number, string> = {
  [DS2S]: 'DS2',
  [DS2]: 'DS2',
  [DS3]: 'DS3',
  [SDT]: 'SDT',
  [ER]: 'ER',
  [AC6]: 'AC6',
  [NR]: 'NR',
}

/** Some of the localization keys in RegionFilters.cs use older class names. */
const regions: Record<string, string> = {
  DS2_Region0: 'Region0',
  SDT_EnvironmentMapEffectBox: 'Environment_Map_Effect',
  AC6_EnvMapPoint: 'Environment_Map_Point',
  AC6_EnvMapEffectBox: 'Environment_Map_Effect_Box',
  AC6_FeMapDisplay: 'FE_Map_Display',
  AC6_AiInformationSharing: 'AI_Information_Sharing',
  AC6_AiTarget: 'AI_Target',
}

export function regionName(game: number | undefined, type: string) {
  const words = type.replace(/([a-z])(?=[A-Z0-9])|([0-9])(?=[A-Z])/g, '$1$2 ')
  const prefix = game === undefined ? undefined : games[game]
  if (!prefix) return words
  const name = regions[`${prefix}_${type}`] ?? words.replaceAll(' ', '_')
  const key = `MAP_Filters_${prefix}_${name}`
  return hasText(key) ? t(key) : words
}

/** RenderFilter bits. Presets also update filters hidden in the current game. */
const bits = {
  MapPiece: 4,
  Object: 32,
  Character: 16,
  DummyEnemy: 524288,
  DummyAsset: 1048576,
  Region: 128,
  Light: 256,
  Collision: 8,
  ConnectCollision: 32768,
  ObjectCollision: 65536,
  Grass: 131072,
  EdgePoint: 262144,
  Wall: 2097152,
  Navmesh: 64,
  NavVolume: 8388608,
  SpeedTree: 512,
  InvasionPoint: 1024,
  MultiPlayerWall: 4194304,
  MapLimit: 16777216,
  FogVolume: 33554432,
}

export function presetFilters(mask: number): Partial<Settings> {
  return Object.fromEntries(
    Object.entries(bits).map(([type, bit]) => [`MapEditor_BasicFilter_${type}`, !!(mask & bit)]),
  )
}

interface Filter {
  key: `MapEditor_BasicFilter_${keyof typeof bits}`
  icon: IconName
  name: string
}

/** The quick bar and the menu have the same game-specific entries (BasicFilters.cs). */
export function filtersOf(game: number | undefined): Filter[] {
  const hasAny = (...games: number[]) => game !== undefined && games.includes(game)
  const thing = hasAny(ER, AC6, NR, DB_NT, DB) ? 'Asset' : 'Object'
  const filter = (key: keyof typeof bits, icon: IconName, name: string, available = true): Filter[] =>
    available ? [{ key: `MapEditor_BasicFilter_${key}`, icon, name: `MAP_Filters_${name}` }] : []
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
    ...filter('Navmesh', 'Blind', 'Navmeshes', !hasAny(DB)),
    ...filter('NavVolume', 'Cube', 'Nav_Volumes', hasAny(AC6)),
    ...filter('SpeedTree', 'Tree', 'Speed_Trees'),
    ...filter('InvasionPoint', 'Globe', 'Invasion_Points', hasAny(ER)),
    ...filter('MultiPlayerWall', 'MapMarker', 'Multiplayer_Walls', hasAny(ER)),
    ...filter('MapLimit', 'MapMarker', 'Map_Limits', hasAny(AC6)),
    ...filter('FogVolume', 'Cloud', 'Fog_Volumes', hasAny(AC6, ER, NR)),
  ]
}
