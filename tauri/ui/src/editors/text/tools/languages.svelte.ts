import { resource, type ProjectApi } from '$lib/api'

/** The languages of the game and the one that the user edits first. Call it while the component is made. */
export function useLanguages(api: ProjectApi) {
  const outdated = (event: { kind: string }) => event.kind === 'locale-changed' || event.kind === 'settings-changed'
  const all = resource(() => api.call('text/languages'), { outdated })
  const primary = resource(() => api.call('text/primary-language'), { outdated })
  return {
    get all() {
      return all.value ?? []
    },
    get primary() {
      return primary.value
    },
    get error() {
      return all.error ?? primary.error
    },
  }
}
