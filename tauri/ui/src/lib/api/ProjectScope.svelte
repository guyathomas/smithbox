<!-- Everything inside belongs to this project: `useProject()` gives it. -->
<script lang="ts">
  import { untrack, type Snippet } from 'svelte'
  import { provideProject, type ProjectId } from './index'

  let { project, children }: { project: ProjectId; children: Snippet } = $props()

  // A context can't change. Another project is another scope: put this in a keyed block or an {#each}
  provideProject(untrack(() => project))
</script>

{@render children()}
