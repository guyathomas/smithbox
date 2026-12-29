<!-- A panel or a tool as the shell shows it. -->
<script lang="ts">
  import { setContext, untrack, type Component } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'

  let {
    of: Shown,
    project,
    view = 0,
  }: { of: Component<Record<string, never>>; project: number; view?: number } = $props()

  provideProject(untrack(() => project))
  setContext<PanelView>(PANEL, {
    editor: 'model',
    panel: 'model/files',
    get view() {
      return view
    },
    get history() {
      return { editor: 'model', view }
    },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
</script>

<div style:height="700px" style:width="620px" style:display="flex" style:flex-direction="column"><Shown /></div>
