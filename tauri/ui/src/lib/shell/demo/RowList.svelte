<script lang="ts">
  import { useProject } from '$lib/api'
  import { SearchField, Toolbar, VirtualList } from '$lib/kit'
  import { defineShortcuts, useView } from '..'

  const api = useProject()
  const view = useView()
  let filter = $state('')
  let done = $state('')
  view.describe('NpcParam')

  defineShortcuts([
    { id: 'Duplicate', context: 'param', run: () => void (done = `duplicate in ${view.view} of ${api.id}`) },
    { id: 'Delete', context: 'param/rows', run: () => void (done = 'delete') },
  ])
</script>

<Toolbar label="Rows"><SearchField value={filter} exact={false} onfilter={(text) => void (filter = text)} /></Toolbar>
<VirtualList source="npcs" args={{ filter }} label="Rows of view {view.view}" />
<output>{done}</output>

<style>
  output:empty {
    display: none;
  }

  output {
    padding: 0 0.5rem;
  }
</style>
