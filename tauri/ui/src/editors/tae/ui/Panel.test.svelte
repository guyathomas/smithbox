<!-- A panel or a tool as the shell shows it. -->
<script lang="ts">
  import { setContext, type Component } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'

  let { of: Shown, view }: { of: Component<Record<string, never>>; view: number } = $props()

  provideProject(1)
  setContext<PanelView>(PANEL, {
    editor: 'tae',
    panel: 'tae/animations',
    get view() {
      return view
    },
    get history() {
      return { editor: 'tae', view }
    },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
</script>

<div style:height="600px" style:display="flex" style:flex-direction="column"><Shown /></div>
