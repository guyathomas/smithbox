<!-- How the active viewport of the view looks. -->
<script lang="ts">
  import { RenderingTool } from '$lib/viewport/panels'
  import { useModels } from '../ui/shared.svelte'

  const { api, view, shared } = useModels()
</script>

<RenderingTool {api} viewport={shared.viewports[view.view]} view={null} />
