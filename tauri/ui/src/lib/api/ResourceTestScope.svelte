<script lang="ts">
  import { ProjectScope } from './index'
  import ResourceTest from './ResourceTest.svelte'

  let { project, add = 0, custom = false }: { project: number; add?: number; custom?: boolean } = $props()
</script>

<ProjectScope {project}><ResourceTest {add} {custom} /></ProjectScope>
