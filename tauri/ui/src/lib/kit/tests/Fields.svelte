<!-- A field whose value belongs to the selected object, beside a list that selects on pointer down, a Cancel and a button. -->
<script lang="ts">
  import { NumberField, TextArea, TextField } from '..'

  interface Props {
    kind?: 'text' | 'number' | 'area'
    oncommit: (text: string, target: { id: number }) => unknown
    onstep?: (steps: number, target: { id: number }, phase: string) => void
  }

  let { kind = 'text', oncommit, onstep }: Props = $props()

  let values = $state<Record<number, string>>({ 1: 'one', 2: 'two' })
  let selected = $state({ id: 1 })
  let shown = $state(true)

  export const select = (id: number) => (selected.id = id)
  export const set = (id: number, value: string) => (values[id] = value)
  export const remove = () => (shown = false)

  const commit = (text: string, target: { id: number }) => {
    const result = oncommit(text, target)
    if (!(result instanceof Promise)) values[target.id] = text
    else result.then(() => (values[target.id] = text)).catch(() => {})
    return result
  }
</script>

{#each [1, 2] as id (id)}
  <div role="option" tabindex="0" aria-selected={selected.id === id} onpointerdown={() => (selected = { id })}>
    Row {id}
  </div>
{/each}
{#if shown}
  {#if kind === 'number'}
    <NumberField value={values[selected.id]!} target={selected} label="Field" oncommit={commit} {onstep} />
  {:else if kind === 'area'}
    <TextArea value={values[selected.id]!} target={selected} label="Field" oncommit={commit} />
  {:else}
    <TextField value={values[selected.id]!} target={selected} label="Field" oncommit={commit} />
  {/if}
{/if}
<button>Other</button>
<button data-cancel>Cancel</button>
