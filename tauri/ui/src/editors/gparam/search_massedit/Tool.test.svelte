<!-- A tool as the shell shows it. -->
<script lang="ts">
  import { setContext } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'
  import MassEdit from './MassEdit.svelte'
  import SearchTool from './SearchTool.svelte'

  let { which, view }: { which: 'search' | 'mass-edit'; view: number } = $props()

  provideProject(1)
  setContext<PanelView>(PANEL, {
    editor: 'gparam',
    panel: 'tools',
    get view() {
      return view
    },
    get history() {
      return { editor: 'gparam', view }
    },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
  const Shown = $derived(which === 'search' ? SearchTool : MassEdit)
</script>

<div style:height="600px" style:display="flex" style:flex-direction="column"><Shown /></div>
