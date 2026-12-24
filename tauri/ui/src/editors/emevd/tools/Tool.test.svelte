<!-- A tool as the shell shows it. -->
<script lang="ts">
  import { setContext } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'
  import Script from '../ui/Script.svelte'
  import Callers from './Callers.svelte'
  import Code from './Code.svelte'
  import MassEdit from './MassEdit.svelte'
  import Palette from './Palette.svelte'
  import Problems from './Problems.svelte'
  import Search from './Search.svelte'
  import Templates from './Templates.svelte'

  const all = {
    search: Search,
    callers: Callers,
    massEdit: MassEdit,
    problems: Problems,
    palette: Palette,
    templates: Templates,
    code: Code,
  }
  interface Props {
    which: keyof typeof all
    project: number
    /** Also the blocks of the event. */
    script?: boolean
  }
  let { which, project, script = false }: Props = $props()

  provideProject((() => project)())
  setContext<PanelView>(PANEL, {
    editor: 'emevd',
    panel: 'tools',
    view: 0,
    history: { editor: 'emevd', view: 0 },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
  const Shown = $derived(all[which])
</script>

<div style:display="flex">
  <div style:height="700px" style:width="420px" style:display="flex" style:flex-direction="column"><Shown /></div>
  {#if script}<div style:height="700px" style:width="600px"><Script /></div>{/if}
</div>
