<!-- A tool as the shell shows it, beside the blocks of the machine. -->
<script lang="ts">
  import { setContext } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'
  import States from '../ui/States.svelte'
  import Callers from './Callers.svelte'
  import Code from './Code.svelte'
  import Palette from './Palette.svelte'
  import Search from './Search.svelte'

  const all = { search: Search, callers: Callers, palette: Palette, code: Code }
  let { which, project }: { which: keyof typeof all; project: number } = $props()

  provideProject((() => project)())
  setContext<PanelView>(PANEL, {
    editor: 'esd',
    panel: 'tools',
    view: 0,
    history: { editor: 'esd', view: 0 },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
  const Shown = $derived(all[which])
</script>

<div style:display="flex">
  <div style:height="700px" style:width="420px" style:display="flex" style:flex-direction="column"><Shown /></div>
  <div style:height="700px" style:width="600px"><States /></div>
</div>
