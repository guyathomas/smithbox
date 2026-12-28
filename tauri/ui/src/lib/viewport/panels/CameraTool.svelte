<script lang="ts">
  import { EmptyState, t } from '$lib/kit'
  import { useViewport } from './active.svelte'
  import CameraPanel from './CameraPanel.svelte'
  const current = useViewport()
</script>

{#if current.id !== undefined}
  {#key current.id}
    <CameraPanel viewport={current.id} />
  {/key}
{:else}
  <EmptyState title={t('VIEWPORT_Editor_Loading')} />
{/if}
