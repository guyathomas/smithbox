<!-- A part of the properties that can be closed. Which ones are closed stays as long as the program runs
     (`EmevdPropertySections.cs`). -->
<script lang="ts" module>
  import { SvelteSet } from 'svelte/reactivity'

  const closed = new SvelteSet<string>()
</script>

<script lang="ts">
  import type { Snippet } from 'svelte'
  import { tooltip } from '$lib/kit'

  interface Props {
    /** The same for the header of an event and for a line. */
    part: 'details' | 'arguments' | 'raw' | 'parameters'
    title: string
    tip: string
    count?: number
    children: Snippet
  }

  let { part, title, tip, count, children }: Props = $props()
</script>

<details
  open={!closed.has(part)}
  ontoggle={(event) => void (event.currentTarget.open ? closed.delete(part) : closed.add(part))}
>
  <summary {@attach tooltip(tip)}>
    {title}
    {#if count !== undefined}<span>({count})</span>{/if}
  </summary>
  {@render children()}
</details>

<style>
  details {
    margin-bottom: 0.4rem;
  }

  summary {
    padding: 0.2rem 0.3rem;
    background: var(--ImGui_Selection);
    cursor: default;
    user-select: none;
  }

  span {
    color: var(--kit-muted);
  }
</style>
