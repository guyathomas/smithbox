<!-- The edits of a view, oldest first, with those that were undone after them. A click on one goes back to before it, or does
     it again. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { tooltip } from '$lib/kit'
  import type { HistoryId } from '../../bindings/contract'
  import type { StepInfo, Steps } from '../../bindings/sb-edit/save_undo'
  import { report } from './report'

  interface Props {
    steps: Steps
    history: HistoryId
    /** `count`: how many steps a click undoes or does again. */
    tip: (count: number, isUndone: boolean) => string
    /** In a box that scrolls and keeps the latest step in sight, with numbers. */
    boxed?: boolean
    /** Leaves the other steps out. Those that are shown keep their numbers. */
    only?: ((step: StepInfo) => boolean) | undefined
  }

  let { steps, history, tip, boxed = false, only = () => true }: Props = $props()

  const api = useProject()
  const done = $derived([...steps.undo].reverse())
  let box: HTMLDivElement

  $effect(() => {
    if (!boxed || !steps.undo[0]) return
    const step = box.querySelector<HTMLElement>('[aria-current]')
    // Not the panel around it
    if (step) box.scrollTop = step.offsetTop - (box.clientHeight - step.offsetHeight) / 2
  })
</script>

{#snippet step({ id, name, details }: StepInfo, at: number)}
  {const isUndone = $derived(at >= done.length)}
  <button
    class={['step', { undone: isUndone }]}
    disabled={!!steps.refused}
    aria-current={at === done.length - 1 ? 'step' : undefined}
    onclick={() => api.call(isUndone ? 'edit/redo-to' : 'edit/undo-to', { ...history, step: id }).catch(report)}
    {@attach tooltip(tip(isUndone ? at - done.length + 1 : done.length - at, isUndone))}
  >
    <span>{boxed ? `${at + 1}. ` : ''}{name}</span>
    {#if details}<span class="details">{details}</span>{/if}
  </button>
{/snippet}

<div bind:this={box} class={{ boxed }}>
  {#each done as one, at (one.id)}{#if only(one)}{@render step(one, at)}{/if}{/each}
  {#each steps.redo as one, at (one.id)}{#if only(one)}{@render step(one, done.length + at)}{/if}{/each}
</div>

<style>
  .boxed {
    position: relative;
    height: 20rem;
    border: 1px solid var(--kit-line);
    overflow-y: auto;
  }

  .step {
    display: flex;
    flex-wrap: wrap;
    column-gap: 0.6rem;
    width: 100%;
    padding: 0.15rem 0.4rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }

  .step:hover:enabled {
    background: var(--ImGui_Selection_Hover);
  }

  .step[aria-current] {
    background: var(--ImGui_Selection);
  }

  .undone {
    opacity: 0.5;
  }

  .details {
    color: var(--kit-muted);
  }
</style>
