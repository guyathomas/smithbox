import { resource } from '$lib/api'
import type { useEmevd } from '../ui/shared.svelte'
import { panelOutdated, run } from '../ui/shared.svelte'
import { searchValue } from './state.svelte'

/** Does the search that a link asks for, `emevd/search/<value>`. For a panel that is always there. */
export function followSearches({ api, view }: ReturnType<typeof useEmevd>) {
  const asked = resource(() => api.call('emevd/search/asked'), { outdated: panelOutdated(api.id, () => view.view) })
  async function follow() {
    // Null when it was done meanwhile
    const value = await api.call('emevd/search/take')
    if (value !== null) searchValue(api, view.view, value)
  }
  $effect(() => {
    if (asked.value != null && view.active) run(follow())
  })
}
