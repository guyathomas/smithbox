<!-- A heading with what is under it. With `open` it can be closed. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Icon, tooltip } from '$lib/kit'

  interface Props {
    title: string
    tip?: string
    open?: boolean
    children: Snippet
  }

  let { title, tip, open = $bindable(), children }: Props = $props()
</script>

<section aria-label={title}>
  {#if open === undefined}
    <h3 {@attach tooltip(tip)}>{title}</h3>
  {:else}
    <h3>
      <button type="button" aria-expanded={open} onclick={() => (open = !open)} {@attach tooltip(tip)}>
        <Icon name={open ? 'CaretDown' : 'CaretRight'} />
        {title}
      </button>
    </h3>
  {/if}
  {#if open !== false}{@render children()}{/if}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }

  h3 {
    align-self: flex-start;
    margin: 0;
    font-size: inherit;
    font-weight: 600;
  }

  button {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    margin: 0;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
  }

  button:hover {
    color: var(--kit-muted);
  }
</style>
