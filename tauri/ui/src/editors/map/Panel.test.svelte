<!-- A panel or a tool as the shell shows it. -->
<script lang="ts">
  import { setContext, untrack, type Component } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'

  interface Props {
    of: Component<Record<string, never>>
    project: number
    view?: number
    /** For a dialog. */
    onclose?: () => void
  }
  let { of: Shown, project, view = 0, ...more }: Props = $props()

  provideProject(untrack(() => project))
  setContext<PanelView>(PANEL, {
    editor: 'map',
    panel: 'map/maps',
    view: untrack(() => view),
    history: { editor: 'map', view: untrack(() => view) },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
</script>

<div style:height="700px" style:width="620px" style:display="flex" style:flex-direction="column">
  <Shown {...more as Record<string, never>} />
</div>
