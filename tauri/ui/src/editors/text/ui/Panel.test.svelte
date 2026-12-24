<!-- The panels as the shell shows them. -->
<script lang="ts">
  import { setContext, untrack } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'
  import ContainerList from './ContainerList.svelte'
  import Contents from './Contents.svelte'
  import Creator from './Creator.svelte'
  import EntryList from './EntryList.svelte'
  import FileList from './FileList.svelte'
  import History from './History.svelte'

  const all = {
    containers: ContainerList,
    files: FileList,
    entries: EntryList,
    contents: Contents,
    creator: Creator,
    history: History,
  }
  let { which, described }: { which: keyof typeof all; described?: (text: string) => void } = $props()

  provideProject(1)
  setContext<PanelView>(PANEL, {
    editor: 'text',
    panel: untrack(() => `text/${which}`),
    view: 0,
    history: { editor: 'text', view: 0 },
    active: true,
    current: true,
    describe: (text) => described?.(text),
    close: () => {},
  })
  const Shown = $derived(all[which])
</script>

<div style:height="500px"><Shown /></div>
