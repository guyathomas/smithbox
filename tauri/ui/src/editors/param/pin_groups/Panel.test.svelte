<script lang="ts">
  import { provideProject } from '$lib/api'
  import PinGroups from './PinGroups.svelte'
  provideProject(7)
</script>

<div style:height="620px" style:width="470px" style:display="flex"><PinGroups /></div>
