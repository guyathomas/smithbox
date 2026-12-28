<script lang="ts">
  import { useProject } from '$lib/api'
  import { FileChecks } from '$lib/game-link'
  import { t } from '$lib/kit'
  import { useView } from '$lib/shell'

  const api = useProject()
  const view = useView()
</script>

{#key view.view}
  <FileChecks
    sources={['Selected', 'Container', 'Modified', 'Vanilla']}
    start={(source) => api.startTask('text/reload/check', { view: view.view, source })}
    hint={t('GAMELINK_Files_TextHint')}
  />
{/key}
