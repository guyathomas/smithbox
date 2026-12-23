<!-- The tool and the notice in the menu bar, as the shell shows them. -->
<script lang="ts">
  import { setContext } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'
  import Notice from './Notice.svelte'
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

<Notice />
<div style:height="600px"><Upgrader /></div>
