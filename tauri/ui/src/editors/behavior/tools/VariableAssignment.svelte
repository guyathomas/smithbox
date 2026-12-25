<!-- Links a variable to a field of many objects (`HavokVariableAssignmentTool.cs`). -->
<script lang="ts">
  import { useBehavior } from '../ui/shared.svelte'
  import Assign from './Assign.svelte'
  import EditTool from './EditTool.svelte'
  import { formsOf } from './state.svelte'

  const behavior = useBehavior()
  const form = formsOf(behavior.api.id, behavior.of.view).assign
</script>

<EditTool {behavior} {form} texts="HAVOK_VarAssign" second="Assign">
  {#snippet edit(found, _, call)}<Assign {behavior} {form} {found} {call} />{/snippet}
</EditTool>
