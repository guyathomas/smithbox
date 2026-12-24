<!-- The event flags of the running game. A double click on one searches the talk and character scripts for it. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { EventFlagTool } from '$lib/event-flags'
  import { useView } from '$lib/shell'
  import { searchValue } from './state.svelte'

  const api = useProject()
  const view = useView()
  const go = (flag: number) => searchValue(api, view.view, String(flag))
</script>

<EventFlagTool searches={[{ label: 'EVENTFLAG_Tool_Find_Esd', go }]} />
