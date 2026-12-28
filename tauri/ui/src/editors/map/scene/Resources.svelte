<!-- What is loaded for the active viewport of the view. -->
<script lang="ts">
  import { t } from '$lib/kit'
  import { ResourceMonitor } from '$lib/viewport/panels'
  import { useMaps } from '../ui/shared.svelte'

  const { view, shared } = useMaps()
  const viewport = $derived(shared.scenes[view.view]?.viewport)
</script>

{#if viewport === undefined}
  <p>{t('VIEWPORT_Rendering_Tool_No_Viewport')}</p>
{:else}
  <ResourceMonitor {viewport} />
{/if}
