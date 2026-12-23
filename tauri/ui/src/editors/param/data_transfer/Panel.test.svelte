<!-- A tool as the shell shows it. -->
<script lang="ts">
  import { setContext, untrack } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'
  import DataTransfer from './DataTransfer.svelte'
  import RowNames from './RowNames.svelte'

  let { tool, project }: { tool: 'csv' | 'names'; project: number } = $props()

  provideProject(untrack(() => project))
  setContext<PanelView>(PANEL, {
    editor: 'param',
    panel: 'param/tools',
    view: 0,
    history: { editor: 'param', view: 0 },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
</script>

<div style:display="flex" style:width="420px" style:height="900px">
  {#if tool === 'csv'}<DataTransfer />{:else}<RowNames />{/if}
</div>
