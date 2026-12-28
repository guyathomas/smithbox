<script lang="ts">
  import { setContext } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'
  import Merge from './Merge.svelte'

  let { project }: { project: number } = $props()
  provideProject((() => project)())
  setContext<PanelView>(PANEL, {
    editor: 'gparam',
    panel: 'tools',
    view: 1,
    history: { editor: 'gparam', view: 1 },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
</script>

<div style:height="800px" style:width="750px" style:display="flex" style:flex-direction="column"><Merge /></div>
