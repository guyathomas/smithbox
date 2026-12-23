<!-- A part of the page that can be closed. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Icon, tooltip } from '$lib/kit'

  interface Props {
    title: string
    tip?: string
    open: boolean
    children: Snippet
  }

  let { title, tip, open = $bindable(), children }: Props = $props()
</script>

<section>
  <button type="button" aria-expanded={open} onclick={() => (open = !open)} {@attach tooltip(tip)}>
    <Icon name={open ? 'CaretDown' : 'CaretRight'} />
    {title}
  </button>
  {#if open}<div class="content">{@render children()}</div>{/if}
</section>

<style>
  section {
    border: 1px solid var(--kit-line);
  }

  button {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    width: 100%;
    min-height: 1.9rem;
    margin: 0;
    padding: 0 0.6rem;
    border: 0;
    background: var(--ImGui_Button);
    color: var(--kit-text);
    font: inherit;
    font-weight: 600;
    text-align: start;
  }

  button:hover {
    background: var(--ImGui_Button_Hovered);
  }

  .content {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    padding: 0.7rem;
  }
</style>
