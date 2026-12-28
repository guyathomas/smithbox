<script lang="ts">
  import { untrack } from 'svelte'
  import { provideProject } from '$lib/api'
  import Panel from '../rendering/Panel.svelte'

  const { project }: { project: number } = $props()
  provideProject(untrack(() => project))
</script>

<Panel viewport={7} />
