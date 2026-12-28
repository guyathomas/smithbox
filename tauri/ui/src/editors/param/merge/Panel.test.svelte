<script lang="ts">
  import { provideProject } from '$lib/api'
  import Merge from './Merge.svelte'
  provideProject(7)
</script>

<div style:height="740px" style:width="560px" style:display="flex"><Merge /></div>
