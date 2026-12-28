<script lang="ts">
  import type { Snippet } from 'svelte'
  import { t, hasText, tooltip } from '$lib/kit'

  let { title, open = false, children }: { title: string; open?: boolean; children: Snippet } = $props()
</script>

<details {open}>
  <summary {@attach tooltip(hasText(title + '_TT') ? t(title + '_TT') : undefined)}>{t(title)}</summary>
  <div>{@render children()}</div>
</details>

<style>
  details {
    border-bottom: 1px solid var(--kit-line);
    min-width: 0;
  }
  summary {
    font-weight: 600;
    padding: 0.6rem 0.3rem;
    cursor: pointer;
  }
  summary:hover {
    background: var(--kit-hover);
  }
  div {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    padding: 0.2rem 0.45rem 0.9rem;
    overflow-wrap: anywhere;
  }
</style>
