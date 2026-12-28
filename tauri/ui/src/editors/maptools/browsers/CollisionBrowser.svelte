<script lang="ts">
  import { tick } from 'svelte'
  import { Rows, SearchField } from '$lib/kit'
  import { label } from './shared'

  let { items, apply }: { items: string[]; apply: (item: string) => void } = $props()
  let query = $state('')
  let exact = $state(false)
  let chosen = $state('')
  let list = $state<Rows>()
  let grid = $state<HTMLDivElement>()
  const rows = $derived(
    items.filter((id) => {
      const token = query.trim().toLowerCase()
      return !token || (exact ? id.toLowerCase() === token : id.toLowerCase().includes(token))
    }),
  )

  async function navigate(event: KeyboardEvent, index: number) {
    if (!list || !['ArrowDown', 'ArrowUp', 'Enter'].includes(event.key)) return
    event.preventDefault()
    const next = index + (event.key === 'Enter' ? 0 : event.key === 'ArrowDown' ? 1 : -1)
    const id = rows[next]
    if (!id) return
    chosen = id
    apply(id)
    list.scrollTo(next)
    await tick()
    grid?.querySelector<HTMLButtonElement>('[data-collision="' + next + '"]')?.focus()
  }
</script>

<SearchField
  value={query}
  {exact}
  label={label('CollisionFilter')}
  onfilter={(q, e) => {
    query = q
    exact = e
  }}
/>
<div class="grid" bind:this={grid}>
  {#if !rows.length}
    <span>{label('NoCollisions')}</span>
  {:else}
    <Rows bind:this={list} count={rows.length} rowHeight={1.7}>
      {#snippet row(i)}
        {#each rows.slice(i, i + 1) as id}
          <button
            data-collision={i}
            aria-pressed={chosen === id}
            onclick={() => (chosen = id)}
            onkeydown={(event) => navigate(event, i)}
            ondblclick={() => apply(id)}
          >
            {id}
          </button>
        {/each}
      {/snippet}
    </Rows>
  {/if}
</div>

<style>
  .grid {
    flex: 1;
    min-height: 7rem;
  }
  button {
    display: block;
    width: 100%;
    height: 100%;
    text-align: start;
    background: transparent;
    color: inherit;
    border: 0;
    font: inherit;
  }
  button:hover,
  button[aria-pressed='true'] {
    background: var(--kit-accent);
  }
</style>
