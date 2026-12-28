<script lang="ts">
  import { provideProject } from '$lib/api'
  import Merge from './Merge.svelte'
  provideProject(41230)
</script>

<div style:height="700px" style:width="520px" style:display="flex"><Merge /></div>
