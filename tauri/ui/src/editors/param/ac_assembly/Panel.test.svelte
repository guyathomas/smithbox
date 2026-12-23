<!-- The tool as the shell shows it. -->
<script lang="ts">
  import { setContext } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'
  import AcAssembly from './AcAssembly.svelte'

  /** Another view has choices of its own. */
  let { view, width }: { view: number; width?: number } = $props()

  provideProject(1)
  setContext<PanelView>(PANEL, {
    editor: 'param',
    panel: 'param/tools',
    get view() {
      return view
    },
    history: { editor: 'param', view: 0 },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
</script>

<div style="display: flex; flex-direction: column; height: 700px" style:width={width && `${width}px`}>
  <AcAssembly />
</div>
