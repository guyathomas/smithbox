<!-- A part of the tool with a heading, or one that can be closed. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { tooltip } from '$lib/kit'

  interface Props {
    title: string
    tip: string
    /** It is closed at first, and below another section. */
    folded?: boolean
    children: Snippet
  }

  let { title, tip, folded = false, children }: Props = $props()
</script>

{#if folded}
  <details>
    <summary {@attach tooltip(tip)}>{title}</summary>
    <div class="content">{@render children()}</div>
  </details>
{:else}
  <section aria-label={title}>
    <h3 {@attach tooltip(tip)}>{title}</h3>
    <div class="content">{@render children()}</div>
  </section>
{/if}

<style>
  h3 {
    margin: 0;
    padding-bottom: 0.2rem;
    border-bottom: 1px solid var(--kit-line);
    font-size: inherit;
    font-weight: 600;
  }

  summary {
    width: max-content;
    color: var(--kit-muted);
  }

  .content {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.5rem;
    padding-top: 0.5rem;
  }
</style>
