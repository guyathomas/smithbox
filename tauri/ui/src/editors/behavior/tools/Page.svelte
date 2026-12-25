<!-- A tool: what it is for, and its parts below each other. -->
<script lang="ts">
  import type { Snippet } from 'svelte'

  let { hint, children }: { hint?: string; children: Snippet } = $props()
</script>

<div class="page">
  {#if hint}<p class="hint">{hint}</p>{/if}
  {@render children()}
</div>

<style>
  .page {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  .page :global(p) {
    margin: 0;
  }

  .page :global(.hint) {
    color: var(--kit-muted);
  }

  .page :global(.warning) {
    color: var(--ImGui_Warning_Text_Color);
  }

  .page :global(.invalid) {
    color: var(--ImGui_Invalid_Text_Color);
  }

  .page :global(.good) {
    color: var(--ImGui_Benefit_Text_Color);
  }

  .page :global(.buttons) {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .page :global(.choices) {
    display: flex;
    flex-wrap: wrap;
    gap: 0.2rem 0.9rem;
  }

  .page :global(.fields) {
    display: grid;
    grid-template-columns: fit-content(45%) minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem 0.5rem;
  }

  .page :global(.line) {
    display: flex;
    gap: 0.3rem;
    min-width: 0;
  }

  /* The last one of a page. Without a height it grows with its rows, and then every one of them is made */
  .page :global(.list) {
    display: flex;
    flex: 1 0 16rem;
    flex-direction: column;
    min-height: 0;
  }
</style>
