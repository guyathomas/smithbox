<!-- What refers to a row, in every editor (`ParamRowTools.ParamReverseLookup_Value`). -->
<script lang="ts">
  import { onDestroy } from 'svelte'
  import { ApiError, useProject } from '$lib/api'
  import { Dialog, EmptyState, ErrorPanel, Progress, Rows, t } from '$lib/kit'
  import { navigate, report } from '$lib/shell'
  import type { Use } from '../../../bindings/contract'

  interface Props {
    /** Its internal name. */
    param: string
    id: number
    onclose: () => void
  }
  let { param, id, onclose }: Props = $props()

  const api = useProject()

  let uses = $state.raw<Use[]>()
  let error = $state.raw<ApiError>()
  let progress = $state.raw<{ part: number | null; message: string }>({ part: null, message: '' })
  let stop = () => {}

  function search() {
    uses = error = undefined
    const task = api.startTask(
      'param/references/uses',
      { param, id },
      { onprogress: (info) => (progress = { part: info.progress, message: info.message }) },
    )
    stop = () => void task.cancel().catch(() => {})
    task.done.then(
      (found) => (uses = found),
      (reason: unknown) => (error = ApiError.from(reason)),
    )
  }
  search()
  onDestroy(() => {
    if (!uses && !error) stop()
  })

  function go(command: string) {
    onclose()
    void navigate(command, api.id).catch(report)
  }

  /** From one with a link to the next. Those just off the screen exist too. */
  function key(event: KeyboardEvent) {
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return
    let row = document.activeElement?.parentElement
    let button: HTMLButtonElement | null | undefined
    while (row && !button) {
      row = (event.key === 'ArrowDown' ? row.nextElementSibling : row.previousElementSibling) as HTMLElement | null
      button = row?.querySelector<HTMLButtonElement>('button:enabled')
    }
    button?.focus()
    event.preventDefault()
  }

  const title = $derived(`${t('PARAM_ReverseLookup_Search_for_References')}: ${param} ${id}`)
  const shown = 20
</script>

{#snippet row(index: number)}
  {const use = $derived(uses?.[index])}
  {#if use}
    <button
      type="button"
      class="use kit-cut"
      disabled={use.command === null}
      onclick={() => use.command !== null && go(use.command)}
    >
      {use.text}
    </button>
  {/if}
{/snippet}

<Dialog bind:open={() => true, (open) => !open && onclose()} {title} width={44}>
  {#if error}
    <ErrorPanel {error} onretry={search} />
  {:else if !uses}
    <Progress value={progress.part} label={title} message={progress.message} />
  {:else if uses.length}
    <div class="uses" style:height="calc({Math.min(uses.length, shown)} * var(--kit-row))">
      <Rows count={uses.length} {row} role="group" aria-label={title} onkeydown={key} />
    </div>
  {:else}
    <EmptyState title={t('PARAM_ReverseLookup_No_Rows')} />
  {/if}
</Dialog>

<style>
  .uses {
    display: grid;
    max-height: calc(100vh - 12rem);
  }

  .use {
    display: block;
    width: 100%;
    height: 100%;
    padding: 0 0.4rem;
    border: 0;
    background: none;
    color: var(--kit-text);
    font: inherit;
    text-align: start;
  }

  .use:hover:enabled,
  .use:focus-visible {
    background: var(--ImGui_Selection);
  }
</style>
