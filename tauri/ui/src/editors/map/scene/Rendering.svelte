<!-- How the active viewport of the view looks. -->
<script lang="ts">
  import { RenderingTool } from '$lib/viewport/panels'
  import { useMaps } from '../ui/shared.svelte'

  const { api, view, shared } = useMaps()
</script>

<RenderingTool {api} viewport={shared.scenes[view.view]?.viewport} view={view.view} />
