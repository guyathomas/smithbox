<!-- A component of this folder in a view of the Param Editor. -->
<script lang="ts">
  import { setContext, type Component } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'

  let { shown, given }: { shown: unknown; given: object } = $props()

  const Shown = $derived(shown as Component<object>)

  provideProject(1)
  setContext<PanelView>(PANEL, {
    editor: 'param',
    panel: 'param/fields',
    view: 0,
    history: { editor: 'param', view: 0 },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
</script>

<div style:display="flex" style:flex-direction="column" style:height="500px"><Shown {...given} /></div>
