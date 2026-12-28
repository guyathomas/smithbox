import { settingsOf } from '$lib/shell'
import type { Mode, PointOptions, Owner } from '../../../bindings/ed-maptools/point-shape'

export const modes: Mode[] = ['Line', 'Plane', 'Box']

// Collision and Light Shell share placement and editing, but not persisted
// settings. A shell is always an outward-facing box.
export function pointSettings(owner: () => Owner) {
  const prefs = settingsOf([
    'MapEditor_CollisionEditor_User_Mode',
    'MapEditor_CollisionEditor_User_Placement',
    'MapEditor_CollisionEditor_User_Spawn_Spacing',
    'MapEditor_CollisionEditor_User_Height',
    'MapEditor_CollisionEditor_User_Closed',
    'MapEditor_CollisionEditor_User_Flip',
    'MapEditor_CollisionEditor_User_Point_Size',
    'MapEditor_CollisionEditor_User_Show_Points',
    'MapEditor_CollisionEditor_User_Show_Preview',
    'MapEditor_LightShell_Placement',
    'MapEditor_LightShell_Spawn_Spacing',
    'MapEditor_LightShell_Height',
    'MapEditor_LightShell_Point_Size',
    'MapEditor_LightShell_Show_Points',
    'MapEditor_LightShell_Show_Preview',
  ])
  const shell = $derived(owner() === 'LightShell')
  const prefix = $derived(shell ? 'MapEditor_LightShell_' : 'MapEditor_CollisionEditor_User_')
  const config = $derived(prefs.values)
  const mode = $derived(shell ? 'Box' : (modes[config.MapEditor_CollisionEditor_User_Mode ?? 0] ?? 'Line'))
  return {
    get ready() {
      return config.MapEditor_CollisionEditor_User_Mode !== undefined
    },
    get show() {
      return config[`${prefix}Show_Points`] ?? true
    },
    list(open: boolean) {
      prefs.set({ [prefix + 'Show_Points']: open })
    },
    read(up: boolean): PointOptions {
      return {
        mode,
        up: shell || up,
        closed: !shell && !!config.MapEditor_CollisionEditor_User_Closed,
        flip: !shell && !!config.MapEditor_CollisionEditor_User_Flip,
        pointSize: Math.max(0.01, config[`${prefix}Point_Size`] ?? (shell ? 0.5 : 0.15)),
        height: Math.max(0.01, config[`${prefix}Height`] ?? (shell ? 20 : 2)),
        preview: config[`${prefix}Show_Preview`] ?? true,
        gizmo: config[`${prefix}Placement`] === 1,
        spacing: Math.max(0, config[`${prefix}Spawn_Spacing`] ?? (shell ? 10 : 2)),
      }
    },
    set(patch: Partial<PointOptions>) {
      prefs.set({
        ...(patch.mode !== undefined && !shell && { MapEditor_CollisionEditor_User_Mode: modes.indexOf(patch.mode) }),
        ...(patch.closed !== undefined && !shell && { MapEditor_CollisionEditor_User_Closed: patch.closed }),
        ...(patch.flip !== undefined && !shell && { MapEditor_CollisionEditor_User_Flip: patch.flip }),
        ...(patch.height !== undefined && { [prefix + 'Height']: patch.height }),
        ...(patch.gizmo !== undefined && { [prefix + 'Placement']: patch.gizmo ? 1 : 0 }),
        ...(patch.spacing !== undefined && { [prefix + 'Spawn_Spacing']: patch.spacing }),
        ...(patch.pointSize !== undefined && { [prefix + 'Point_Size']: patch.pointSize }),
        ...(patch.preview !== undefined && { [prefix + 'Show_Preview']: patch.preview }),
      })
    },
  }
}
