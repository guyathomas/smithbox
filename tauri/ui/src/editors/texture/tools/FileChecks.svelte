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
    sources={['Selected', 'Saved']}
    hint={t('GAMELINK_Files_SavedHint')}
    start={(source) => api.startTask('texture/reload/check', { view: view.view, source })}
  />
{/key}
