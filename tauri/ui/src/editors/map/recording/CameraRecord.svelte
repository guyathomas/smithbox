<script lang="ts">
  import { useProject } from '$lib/api'
  import { EmptyState, t } from '$lib/kit'
  import { useViewport } from '$lib/viewport/panels/active.svelte'
  import CameraRecordPanel from './CameraRecordPanel.svelte'
  import { recorderFor } from './recorder.svelte'

  const api = useProject()
  const current = useViewport()
  const recorder = $derived(recorderFor(api, current.id))
</script>

{#if recorder}
  {#key recorder}
    <CameraRecordPanel {recorder} />
  {/key}
{:else}
  <EmptyState title={t('MAP_CameraRecord_Status_No_Viewport')} />
{/if}
