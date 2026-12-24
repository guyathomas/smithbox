<!-- The panels as the shell shows them. -->
<script lang="ts">
  import { setContext, untrack } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'
  import FileList from './FileList.svelte'
  import MachineList from './MachineList.svelte'
  import Properties from './Properties.svelte'
  import States from './States.svelte'

  let { which }: { which: 'files' | 'machines' | 'states' | 'properties' } = $props()

  provideProject(1)
  setContext<PanelView>(PANEL, {
    editor: 'esd',
    panel: untrack(() => `esd/${which}`),
    view: 0,
    history: { editor: 'esd', view: 0 },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
  const Shown = $derived({ files: FileList, machines: MachineList, states: States, properties: Properties }[which])
</script>

<div style:height="500px" style:width="900px"><Shown /></div>
