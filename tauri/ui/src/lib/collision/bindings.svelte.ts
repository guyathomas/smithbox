import { callApp, resource } from '$lib/api'

export function useBindings() {
  const keys = resource(() => callApp('settings/keybinds'), { outdated: (event) => event.kind === 'settings-changed' })
  return {
    get pick() {
      return (
        keys.value?.mouse
          .find((k) => k.id === 'Viewport_Picking_Action')
          ?.bindings.map((b) => b.text)
          .join(' / ') ?? '…'
      )
    },
    shortcut(name: string) {
      return (
        keys.value?.keys
          .find((k) => k.id === 'MapEditor_CollisionEditor_' + name)
          ?.bindings.map((b) => b.text)
          .join(' / ') ?? '…'
      )
    },
  }
}
