<!-- The tool as the shell shows it. -->
<script lang="ts">
  import { setContext } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'
  import Patches from './Patches.svelte'

  // One of its own, because what the tool is set to is kept for each
  let { project }: { project: number } = $props()

  // svelte-ignore state_referenced_locally
  provideProject(project)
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

<div style:height="600px" style:display="flex"><Patches /></div>
