<!-- The tool as the Tools panel shows it. -->
<script lang="ts">
  import { ProjectScope } from '$lib/api'
  import { EventFlagTool, type FlagSearch } from '..'

  let props: { searches?: FlagSearch[]; click?: 'search' | 'toggle' } = $props()
</script>

<ProjectScope project={1}><EventFlagTool {...props} /></ProjectScope>
