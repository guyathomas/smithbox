<!-- The event flags of the running game. A click on one changes it, as in the C# Param Editor. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { EventFlagTool } from '$lib/event-flags'
  import { findValue } from '../finders_compare/find'

  const api = useProject()
  const searches = [{ label: 'EVENTFLAG_Tool_Find_Params', go: (flag: number) => findValue(api, String(flag)) }]
</script>

<EventFlagTool {searches} click="toggle" />
