<!-- The panel as the shell shows it. -->
<script lang="ts">
  import { setContext, untrack } from 'svelte'
  import { provideProject } from '$lib/api'
  import { PANEL } from '$lib/shell/define'
  import type { PanelView } from '$lib/shell'
  import FieldList from './FieldList.svelte'

  let { view = 0 }: { view?: number } = $props()

  provideProject(1)
  setContext<PanelView>(PANEL, {
    editor: 'param',
    panel: 'param/fields',
    view: untrack(() => view),
    history: { editor: 'param', view: untrack(() => view) },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
</script>

<div style:height="400px"><FieldList /></div>
