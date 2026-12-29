<script lang="ts">
  import { ProjectScope } from '$lib/api'
  import Browser from '../Browser.svelte'

  let { projects = [1] }: { projects?: number[] } = $props()
</script>

{#each projects as project, index (index)}
  <ProjectScope {project}>
    <div style="height: 24rem; width: 42rem">
      <Browser kind="Asset" onactivate={() => {}} />
    </div>
  </ProjectScope>
{/each}
