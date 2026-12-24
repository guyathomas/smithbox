import { untrack } from 'svelte'
import { callApp, resource, type ApiError, type Event } from '$lib/api'
import type { Settings } from '../../bindings/sb-settings/settings'

export type SettingsChange = Partial<Settings>

export interface LiveSettings {
  /** Undefined until they are there. */
  readonly value: Settings | undefined
  readonly error: ApiError | undefined
  /** Changes some of them. What fails is taken back. */
  change(values: SettingsChange): Promise<void>
}

export const changesSettings = (event: Event) => event.kind === 'settings-changed'

/** The settings of the program, to show and to change. Call it while a component is made. */
export function liveSettings(): LiveSettings {
  /** What was changed here counts at once: the next change may come before the program has answered, and builds on it. */
  let made = $state.raw<SettingsChange[]>([])
  const answer = resource(
    async () => {
      // A question waits for the changes before it, so its answer holds them
      const held = untrack(() => made)
      return { settings: (await callApp('settings/get', {})) as Settings, held }
    },
    { outdated: changesSettings },
  )
  const isNew = (values: SettingsChange) => !answer.value?.held.includes(values)
  const value = $derived(answer.value && (Object.assign({}, answer.value.settings, ...made.filter(isNew)) as Settings))
  return {
    get value() {
      return value
    },
    get error() {
      return answer.error
    },
    async change(values) {
      made = [...made.filter(isNew), values]
      try {
        await callApp('settings/set', { values })
      } catch (error) {
        made = made.filter((other) => other !== values)
        throw error
      }
    },
  }
}
