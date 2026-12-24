<!-- The panels as the shell shows them. -->
<script lang="ts">
  import { setContext, untrack } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'
  import DataTransfer from '../transfer/DataTransfer.svelte'
  import FieldList from './FieldList.svelte'
  import FileList from './FileList.svelte'
  import GroupList from './GroupList.svelte'
  import ValueList from './ValueList.svelte'

  let {
    which,
    described,
  }: { which: 'files' | 'groups' | 'fields' | 'values' | 'transfer'; described?: (text: string) => void } = $props()

  provideProject(1)
  setContext<PanelView>(PANEL, {
    editor: 'gparam',
    panel: untrack(() => `gparam/${which}`),
    view: 0,
    history: { editor: 'gparam', view: 0 },
    active: true,
    current: true,
    describe: (text) => described?.(text),
    close: () => {},
  })
  const Shown = $derived(
    { files: FileList, groups: GroupList, fields: FieldList, values: ValueList, transfer: DataTransfer }[which],
  )
</script>

<div style:height="400px"><Shown /></div>
