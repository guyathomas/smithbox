<!-- The panels as the shell shows them. -->
<script lang="ts">
  import { setContext, untrack } from 'svelte'
  import { provideProject } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'
  import History from './History.svelte'
  import ParamList from './ParamList.svelte'
  import RowList from './RowList.svelte'

  let { which, described }: { which: 'params' | 'rows' | 'history'; described?: (text: string) => void } = $props()

  provideProject(1)
  setContext<PanelView>(PANEL, {
    editor: 'param',
    panel: untrack(() => `param/${which}`),
    view: 0,
    history: { editor: 'param', view: 0 },
    active: true,
    current: true,
    describe: (text) => described?.(text),
    close: () => {},
  })
  const Shown = $derived({ params: ParamList, rows: RowList, history: History }[which])
</script>

<div style:height="400px"><Shown /></div>
