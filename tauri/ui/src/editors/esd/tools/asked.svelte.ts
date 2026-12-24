import { resource } from '$lib/api'
import { panelOutdated, run, type Esd } from '../ui/shared.svelte'
import { searchValue } from './state.svelte'

/** Does the search that a link asks for, `esd/search/<value>`. For a panel that is always there. */
export function followSearches({ api, view }: Esd) {
  const asked = resource(() => api.call('esd/search/asked'), { outdated: panelOutdated(api.id, () => view.view) })
  async function follow() {
    // Null when it was done meanwhile
    const value = await api.call('esd/search/take')
    if (value !== null) searchValue(api, view.view, value)
  }
  $effect(() => {
    if (asked.value != null && view.active) run(follow())
  })
}
