import { settingsOf } from '$lib/shell'
import type { Layer, FallOptions, Reduce, WallDirection } from '../../../bindings/ed-maptools/collision'

export const directions: WallDirection[] = ['All', 'North', 'East', 'South', 'West']
const switches = {
  High: 'MapEditor_CollisionEditor_Create_High',
  Low: 'MapEditor_CollisionEditor_Create_Low',
  FallProtection: 'MapEditor_CollisionEditor_Create_Fall',
} as const

export function creationSettings() {
  const prefs = settingsOf([
    switches.High,
    switches.Low,
    switches.FallProtection,
    'PlacementOrb_Distance',
    'MapEditor_CollisionEditor_Show_Create_Parameters',
    'MapEditor_CollisionEditor_Show_Create_Material',
    'MapEditor_CollisionEditor_Show_Create_Preview',
    'MapEditor_CollisionEditor_Show_Create_Fall',
    'MapEditor_CollisionEditor_Show_Flver_Meshes',
    'MapEditor_CollisionEditor_Show_Flver_Simplify',
    'MapEditor_CollisionEditor_Flver_Simplify',
    'MapEditor_CollisionEditor_Flver_Simplify_Target',
    'MapEditor_CollisionEditor_Flver_Simplify_Max_Error',
    'MapEditor_CollisionEditor_Flver_Simplify_Lock_Borders',
    'MapEditor_CollisionEditor_Fall_Direction',
    'MapEditor_CollisionEditor_Fall_Height',
    'MapEditor_CollisionEditor_Fall_Height_AC6',
    'MapEditor_CollisionEditor_Fall_Filter',
    'MapEditor_CollisionEditor_Fall_Drop_Only',
    'MapEditor_CollisionEditor_Fall_Min_Drop',
    'MapEditor_CollisionEditor_User_Mode',
  ])
  const values = $derived(prefs.values)
  return {
    get config() {
      return values
    },
    set: prefs.set,
    get ready() {
      return values[switches.High] !== undefined
    },
    checked(layer: Layer) {
      return values[switches[layer]] ?? layer !== 'FallProtection'
    },
    choose(layer: Layer, on: boolean) {
      return prefs.set({ [switches[layer]]: on })
    },
    get simplify(): Reduce | null {
      if (!values.MapEditor_CollisionEditor_Flver_Simplify) return null
      return {
        target: values.MapEditor_CollisionEditor_Flver_Simplify_Target ?? 25,
        error: values.MapEditor_CollisionEditor_Flver_Simplify_Max_Error ?? 0.25,
        locked: values.MapEditor_CollisionEditor_Flver_Simplify_Lock_Borders ?? true,
      }
    },
    fall(armored: boolean): FallOptions {
      return {
        direction: directions[values.MapEditor_CollisionEditor_Fall_Direction ?? 0] ?? 'All',
        height: armored
          ? (values.MapEditor_CollisionEditor_Fall_Height_AC6 ?? 10)
          : (values.MapEditor_CollisionEditor_Fall_Height ?? 1.8),
        drop:
          (values.MapEditor_CollisionEditor_Fall_Drop_Only ?? true)
            ? (values.MapEditor_CollisionEditor_Fall_Min_Drop ?? 1)
            : null,
        filter: values.MapEditor_CollisionEditor_Fall_Filter ?? 1,
      }
    },
  }
}
export type CreationSettings = ReturnType<typeof creationSettings>
