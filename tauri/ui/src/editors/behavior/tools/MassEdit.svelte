<!-- Changes fields of many objects (`HavokMassEditTool.cs`). -->
<script lang="ts">
  import { useBehavior } from '../ui/shared.svelte'
  import Edit from './Edit.svelte'
  import EditTool from './EditTool.svelte'
  import { formsOf } from './state.svelte'

  const behavior = useBehavior()
  const form = formsOf(behavior.api.id, behavior.of.view).massEdit
</script>

<EditTool {behavior} {form} texts="HAVOK_MassEdit" second="Edit">
  {#snippet edit(found, isOther, call)}<Edit {behavior} {form} {found} {isOther} {call} />{/snippet}
</EditTool>
