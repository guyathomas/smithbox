<!-- A heading with what belongs to it, as `GUI.SimpleHeader`. With `open` it has an eye, for what can be hidden, as
     `GUI.ConditionalHeader`; what that is, the children decide. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { t } from './backend.svelte'
  import IconButton from './IconButton.svelte'
  import { tooltip } from './tooltip'

  interface Props {
    title: string
    tip?: string
    open?: boolean
    /** The last one of a page, whose list takes the space that is left. */
    fill?: boolean
    children: Snippet
  }

  let { title, tip, open = $bindable(), fill = false, children }: Props = $props()
</script>

<section class={{ fill }}>
  <header>
    <h3><span {@attach tooltip(tip || undefined)}>{title}</span></h3>
    {#if open !== undefined}
      <IconButton
        plain
        icon={open ? 'Eye' : 'EyeSlash'}
        label={t('KIT_Toggle_Section', title)}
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

  /* The list takes the room, not the search over it */
  .fill > :global([role='search']) {
    flex: none;
  }

  header {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    padding-bottom: 0.1rem;
    border-bottom: 1px solid var(--kit-line);
  }

  h3 {
    margin: 0;
    font-size: inherit;
    font-weight: 600;
  }

  section :global(p) {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
