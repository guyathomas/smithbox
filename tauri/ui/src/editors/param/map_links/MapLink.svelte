<!-- A button under a field that goes to a map or a model (`ParamMapReferences`). -->
<script lang="ts">
  import { onAnyEvent, onMissedEvents, useProject, type Task } from '$lib/api'
  import { Button } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import { navigate, report } from '$lib/shell'
  import type { Treasure } from '../../../bindings/ed-map/param-links'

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

  let found = $state<number>()
  let visit: (() => void) | undefined

  $effect(() => {
    found = undefined
    if (command !== null || row === null) return
    const id = row
    let pending: Task<Treasure | null> | undefined
    let timer: number | undefined
    let again = false
    let follow = false

    // Only one file read at a time, including while maps load. An edit during
    // a read invalidates its result even if the row's unique ID didn't change.
    const find = () => {
      window.clearTimeout(timer)
      if (pending) {
        again = true
        return
      }
      const task = api.startTask('map/treasure/find', { row: id })
      pending = task
      const finish = (treasure: Treasure | null, error?: unknown) => {
        if (pending !== task || row !== id || command !== null) return
        pending = undefined
        if (again) {
          again = false
          find()
          return
        }
        found = treasure ? id : undefined
        if (error) report(error)
        if (follow && treasure) void navigate(`map/select/${treasure.map}/${treasure.part}/Part`, api.id).catch(report)
        follow = false
      }
      void task.done.then(
        (treasure) => finish(treasure),
        (error: unknown) => finish(null, error),
      )
    }
    // A closed MSB can also have changed outside the app since the button appeared.
    visit = () => {
      follow = true
      find()
    }
    const stop = onAnyEvent((event) => {
      if (event.kind === 'doc-changed' && event.project === api.id) {
        // A gizmo drag can emit a change every frame. Group those updates
        // while still invalidating a pending navigation immediately.
        if (pending) again = true
        else {
          window.clearTimeout(timer)
          timer = window.setTimeout(find, 100)
        }
      }
      if (
        event.kind === 'view-changed' &&
        event.project === api.id &&
        event.editor === 'map' &&
        (event.change === 'Active' || event.change === 'Closed')
      )
        find()
    })
    const reconnect = onMissedEvents(find)
    find()
    return () => {
      stop()
      reconnect()
      window.clearTimeout(timer)
      visit = undefined
      void pending?.cancel().catch(report)
      pending = undefined
    }
  })
</script>

{#if command !== null || found === row}
  <span class="link">
    <Button {tip} onclick={() => (command === null ? visit?.() : void navigate(command, api.id).catch(report))}>
      {label}
    </Button>
  </span>
{/if}

<style>
  .link {
    display: grid;
    padding: 0.1rem 0;
  }
</style>
