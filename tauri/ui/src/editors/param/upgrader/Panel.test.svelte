<!-- The tool as the shell shows it. -->
<script lang="ts">
  import { setContext } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'
  import Upgrader from './Upgrader.svelte'

  provideProject(1)
  setContext<PanelView>(PANEL, {
    editor: 'param',
    panel: 'param/tools',
    view: 2,
    history: { editor: 'param', view: 0 },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
</script>

<div style:height="600px"><Upgrader /></div>
