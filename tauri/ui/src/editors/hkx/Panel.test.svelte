<!-- A panel or a tool as the shell shows it. -->
<script lang="ts">
  import { setContext, untrack, type Component } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'

  interface Props {
    of: Component<Record<string, never>>
    project: number
    panel: string
    /** The one of the panel when it isn't in its id. */
    editor?: string
  }
  let { of: Shown, project, panel, editor: given }: Props = $props()

  provideProject(untrack(() => project))
  const id = untrack(() => panel)
  const editor = untrack(() => given) ?? id.split('/')[0]!
  setContext<PanelView>(PANEL, {
    editor,
    panel: id,
    view: 0,
    history: { editor, view: 0 },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
</script>

<div style:height="700px" style:width="620px" style:display="flex" style:flex-direction="column"><Shown /></div>
