<!-- What the tools have in common: what they say without a character or a clip, and how their fields look. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { EmptyState, ErrorPanel, t } from '$lib/kit'
  import type { Animations } from '../ui/shared.svelte'

  interface Props {
    animations: Animations
    /** Whether it is about the selected clip. */
    clip?: boolean
    /** Said without a character. */
    none?: string
    children: Snippet
  }
  const { animations, clip = false, none = 'ANIM_Clips_No_Character', children }: Props = $props()
  const { state, clips } = $derived(animations)
</script>

{#if state.error && !state.value}
  <ErrorPanel error={state.error} onretry={state.refresh} />
{:else if state.value && !animations.open}
  <EmptyState title={t(none)} />
{:else if clip && clips.value && !animations.selected}
  <EmptyState title={t('ANIM_Clip_None')} />
{:else if animations.open && (!clip || animations.selected)}
  <div class="page">{@render children()}</div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.5rem;
  }

  .page :global(p) {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .page :global(.muted) {
    color: var(--kit-muted);
  }

  .page :global(.warning) {
    color: var(--ImGui_Warning_Text_Color);
  }

  /* A name before what it is about */
  .page :global(.named) {
    display: grid;
    grid-template-columns: 7rem minmax(0, 1fr);
    align-items: center;
  }

  .page :global(.wide) {
    display: flex;
    flex-direction: column;
  }

  .page :global(.line) {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
</style>
