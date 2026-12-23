<!-- A page as the shell's Tools panel shows it, or some rows in the colours of the filter. -->
<script lang="ts">
  import { setContext, untrack, type Component } from 'svelte'
  import { provideProject, type ListRow } from '$lib/api'
  import type { PanelView } from '$lib/shell'
  import { PANEL } from '$lib/shell/define'
  import Marked from './Marked.svelte'
  import { rowMarks, type Marks } from './marks.svelte'

  interface Props {
    /** What was typed stays with a project, so each test has another one. */
    project: number
    page?: Component
    rows?: ListRow[]
  }
  let { project, page, rows }: Props = $props()

  provideProject(untrack(() => project))
  setContext<PanelView>(PANEL, {
    editor: 'param',
    panel: 'param/tools',
    view: 0,
    history: { editor: 'param', view: 0 },
    active: true,
    current: true,
    describe: () => {},
    close: () => {},
  })
  const marks: Marks | undefined = untrack(() => rows) && rowMarks(() => 7)
  const Shown = $derived(page)
</script>

<div style:height="600px" style:width="400px" style:display="flex">
  {#if Shown}<Shown />{/if}
  {#if marks}
    {#each rows as row (row.id)}<Marked {marks} {row}>{row.cells[0]}</Marked>{/each}
  {/if}
</div>
