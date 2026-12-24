import { callApp, resource } from '$lib/api'
import type { Settings } from '../../bindings/sb-settings/settings'
import { report } from './report'

/** Settings that follow what is set elsewhere. Call it while a component is made. */
export function settingsOf<const K extends keyof Settings>(keys: readonly K[]) {
  const stored = resource<Partial<Settings>>(() => callApp('settings/get', { keys: [...keys] }), {
    outdated: (event) =>
      event.kind === 'settings-changed' && (!event.keys.length || keys.some((key) => event.keys.includes(key))),
  })
  return {
    get values(): Partial<Pick<Settings, K>> {
      return stored.value ?? {}
    },
    set: (values: Partial<Pick<Settings, K>>) => void callApp('settings/set', { values }).catch(report),
  }
}
