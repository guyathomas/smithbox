<!-- A button under a field that goes to a map or a model (`ParamMapReferences`). -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import { navigate, report } from '$lib/shell'

  /** From `param_links/buttons.rs`. */
  interface Data {
    label: string
    tip: string
    /** Null for an item lot, whose treasure has to be searched in the map. */
    command: string | null
    /** The unique id of the row of the item lot. */
    row: number | null
  }

  let { data }: PartProps = $props()

  const api = useProject()
  const { label, tip, command, row } = $derived(data as Data)

  let found = $state<{ row: number; command: string }>()
  const target = $derived(command ?? (found?.row === row ? found?.command : undefined))

  $effect(() => {
    if (command !== null || row === null) return
    const task = api.startTask('map/treasure/find', { row })
    let isGone = false
    void task.done
      .then((treasure) => {
        if (treasure && !isGone) found = { row, command: `map/select/${treasure.map}/${treasure.part}` }
      })
      .catch((error: unknown) => {
        if (!isGone) report(error)
      })
    return () => {
      isGone = true
      task.cancel()
    }
  })
</script>

{#if target !== undefined}
  <span class="link">
    <Button {tip} onclick={() => void navigate(target, api.id).catch(report)}>{label}</Button>
  </span>
{/if}

<style>
  .link {
    display: grid;
    padding: 0.1rem 0;
  }
</style>
