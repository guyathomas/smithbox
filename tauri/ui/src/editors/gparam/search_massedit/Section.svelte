<!-- A heading with what belongs to it. With `open` it has an eye, for what can be hidden. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { IconButton, t, tooltip } from '$lib/kit'

  interface Props {
    title: string
    tip?: string
    open?: boolean
    /** The last one, whose list takes the space that is left. */
    fill?: boolean
    children: Snippet
  }

  let { title, tip, open = $bindable(), fill = false, children }: Props = $props()
</script>

<section aria-label={title} class={{ fill }}>
  <header>
    <h3 {@attach tooltip(tip)}>{title}</h3>
    {#if open !== undefined}
      <IconButton
        plain
        icon={open ? 'Eye' : 'EyeSlash'}
        label={t('GPARAM_Tool_Toggle_Section', title)}
        pressed={open}
        onclick={() => (open = !open)}
      />
    {/if}
  </header>
  {@render children()}
</section>

<style>
  section {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 0.3rem;
    min-width: 0;
  }

  .fill {
    flex: 1 0 auto;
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

  section :global(.warning) {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
