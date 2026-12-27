<!-- A panel or a tool as the shell shows it. -->
<script lang="ts">
  import { setContext, untrack, type Component } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'

  interface Props {
    of: Component<Record<string, never>>
    project: number
    /** For a dialog. */
    onclose?: () => void
  }
  let { of: Shown, project, ...more }: Props = $props()

  provideProject(untrack(() => project))
  setContext<PanelView>(PANEL, {
    editor: 'map',
    panel: 'map/maps',
    view: 0,
    history: { editor: 'map', view: 0 },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
</script>

<div style:height="700px" style:width="620px" style:display="flex" style:flex-direction="column">
  <Shown {...more as Record<string, never>} />
</div>
