<!-- The panels as the shell shows them. -->
<script lang="ts">
  import { setContext, untrack } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'
  import EventList from './EventList.svelte'
  import FileList from './FileList.svelte'
  import Properties from './Properties.svelte'
  import Script from './Script.svelte'

  let { which }: { which: 'files' | 'events' | 'script' | 'properties' } = $props()

  provideProject(1)
  setContext<PanelView>(PANEL, {
    editor: 'emevd',
    panel: untrack(() => `emevd/${which}`),
    view: 0,
    history: { editor: 'emevd', view: 0 },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
  const Shown = $derived({ files: FileList, events: EventList, script: Script, properties: Properties }[which])
</script>

<div style:height="400px" style:width="900px"><Shown /></div>
