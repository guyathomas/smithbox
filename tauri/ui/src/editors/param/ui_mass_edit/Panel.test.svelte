<!-- The panel as the shell shows it. -->
<script lang="ts">
  import { setContext, untrack } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'
  import MassEdit from './MassEdit.svelte'

  let { view = 0 }: { view?: number } = $props()

  provideProject(1)
  setContext<PanelView>(PANEL, {
    editor: 'param',
    panel: 'param/mass-edit',
    view: untrack(() => view),
    history: { editor: 'param', view: 0 },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
</script>

<div style="display: flex; flex-direction: column; width: 480px; height: 700px"><MassEdit /></div>
