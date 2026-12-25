<!-- The icon in a project, as a grid of params shows it. -->
<script lang="ts">
  import { provideProject } from '$lib/api'
  import Icon from './Icon.svelte'

  let { data }: { data: unknown } = $props()

  provideProject(1)
</script>

<Icon {data} />
