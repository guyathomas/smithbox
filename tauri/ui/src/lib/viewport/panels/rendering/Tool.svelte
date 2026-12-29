<script lang="ts">
  import { useProject } from '$lib/api'
  import { EmptyState, t } from '$lib/kit'
  import { useView } from '$lib/shell'
  import { useViewport } from '../active.svelte'
  import RenderingTool from '../RenderingTool.svelte'
  import Panel from './Panel.svelte'

  const current = useViewport()
  const view = useView()
  const api = useProject()
</script>

{#if current.id !== undefined}
  {#key current.id}
    {#if view.editor === 'map' || view.editor === 'model'}
      <RenderingTool {api} viewport={current.id} view={view.editor === 'map' ? view.view : null} />
    {:else}
      <!-- Editor previews can have a private lighting selection and unsaved GPARAMs. -->
      <Panel viewport={current.id} />
    {/if}
  {/key}
{:else}
  <EmptyState title={t('VIEWPORT_Rendering_Tool_No_Viewport')} />
{/if}
