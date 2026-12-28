<script lang="ts">
  import { useProject } from '$lib/api'
  import { FileChecks } from '$lib/game-link'
  import { useView } from '$lib/shell'

  const api = useProject()
  const view = useView()
</script>

{#key view.view}
  <FileChecks
    sources={['Selected', 'Modified', 'Vanilla']}
    start={(source) => api.startTask('material/reload/check', { view: view.view, source })}
  />
{/key}
