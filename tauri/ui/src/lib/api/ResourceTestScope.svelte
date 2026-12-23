<script lang="ts">
  import { ProjectScope } from './index'
  import ResourceTest from './ResourceTest.svelte'

  let { project, add = 0 }: { project: number; add?: number } = $props()
</script>

<ProjectScope {project}><ResourceTest {add} /></ProjectScope>
