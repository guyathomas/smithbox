<!-- A tool as the shell shows it. -->
<script lang="ts">
  import { setContext } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'
  import Coverage from './Coverage.svelte'
  import Merge from './Merge.svelte'
  import Replace from './Replace.svelte'
  import Search from './Search.svelte'
  import Sync from './Sync.svelte'
  import Transfer from './Transfer.svelte'

  const all = { search: Search, replace: Replace, sync: Sync, transfer: Transfer, coverage: Coverage, merge: Merge }
  let { which, project }: { which: keyof typeof all; project: number } = $props()

  provideProject((() => project)())
  setContext<PanelView>(PANEL, {
    editor: 'text',
    panel: 'tools',
    view: 0,
    history: { editor: 'text', view: 0 },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
  const Shown = $derived(all[which])
</script>

<div style:height="600px" style:display="flex" style:flex-direction="column"><Shown /></div>
