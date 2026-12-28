<!-- What is loaded for the active viewport of the view. -->
<script lang="ts">
  import { t } from '$lib/kit'
  import { ResourceMonitor } from '$lib/viewport/panels'
  import { useModels } from '../ui/shared.svelte'

  const { view, shared } = useModels()
  const viewport = $derived(shared.viewports[view.view])
</script>

{#if viewport === undefined}
  <p>{t('VIEWPORT_Rendering_Tool_No_Viewport')}</p>
{:else}
  <ResourceMonitor {viewport} />
{/if}
