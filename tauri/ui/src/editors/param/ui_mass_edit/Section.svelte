<!-- A heading with what belongs to it. With `open` it has an eye, for what can be hidden. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { IconButton, t, tooltip } from '$lib/kit'
  import { keepFocus } from './focus'

  interface Props {
    title: string
    tip?: string
    open?: boolean
    /** Before the title. */
    start?: Snippet
    children?: Snippet
  }

  let { title, tip, open = $bindable(), start, children }: Props = $props()
</script>

<section aria-label={title} {@attach keepFocus}>
  <header>
    {@render start?.()}
    <h3 {@attach tooltip(tip)}>{title}</h3>
    {#if open !== undefined}
      <IconButton
        plain
        icon={open ? 'Eye' : 'EyeSlash'}
        label={t('PARAM_MassEdit_Toggle_Section', title)}
        pressed={open}
        onclick={() => (open = !open)}
      />
    {/if}
  </header>
  {@render children?.()}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    padding: 0.3rem 0.5rem 0.5rem;
  }

  header {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    min-height: var(--kit-control);
    border-bottom: 1px solid var(--kit-line);
  }

  h3 {
    margin: 0;
    font: inherit;
    font-weight: 600;
  }

  section :global(p) {
    margin: 0;
  }
</style>
