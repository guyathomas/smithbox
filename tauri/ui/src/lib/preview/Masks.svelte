<!-- Arrow navigation changes the visible meshes, just like clicking an NpcParam row. -->
<script lang="ts">
  import { tick } from 'svelte'
  import { ApiError, resource, useProject } from '$lib/api'
  import { Button, ErrorPanel, Rows, t } from '$lib/kit'
  import type { MaskChoice } from '../../bindings/ed-preview/wardrobe'

  interface Props {
    model: string
    selected: MaskChoice | null
    onchange: (choice: MaskChoice | null) => Promise<unknown>
  }
  let { model, selected, onchange }: Props = $props()
  const api = useProject()
  const catalog = resource(() => api.call('preview/wardrobe/masks', model))
  const entries = $derived(catalog.value?.kind === 'rows' ? catalog.value.rows : [])
  let list = $state<Rows>()
  let area = $state<HTMLDivElement>()
  let failure = $state.raw<ApiError>()
  let action = 0
  async function select(choice: MaskChoice | null) {
    const ticket = ++action
    failure = undefined
    try {
      await onchange(choice)
    } catch (reason) {
      if (ticket === action) failure = ApiError.from(reason)
    }
  }
  async function move(event: KeyboardEvent, index: number) {
    if (!list) return
    const size = list.pageSize()
    const offsets: Record<string, number> = {
      ArrowDown: 1,
      ArrowUp: -1,
      PageUp: -size,
      PageDown: size,
      Home: -index,
      End: entries.length - index - 1,
    }
    const step = offsets[event.key]
    if (step === undefined) return
    event.preventDefault()
    const next = Math.max(0, Math.min(entries.length - 1, index + step))
    const entry = entries[next]
    if (!entry || index === next) return
    void select(entry.choice)
    list.scrollTo(next)
    await tick()
    area?.querySelector<HTMLButtonElement>('[data-row="' + next + '"]')?.focus()
  }
</script>

<div class="masks">
  <span>{t('MODEL_MaskToggler_Hint')}</span>
  {#if failure}<ErrorPanel error={failure} />{/if}
  {#if catalog.error}
    <ErrorPanel error={catalog.error} onretry={catalog.refresh} />
  {:else if catalog.value?.kind === 'unsupported'}
    <span>{t('MODEL_MaskToggler_Invalid_Project')}</span>
  {:else if catalog.value?.kind === 'missing'}
    <span>{t('MODEL_MaskToggler_No_Npc_Param')}</span>
  {:else if catalog.value}
    <Button onclick={() => select(null)}>{t('PREVIEW_Masks_All')}</Button>
    {#if !entries.length}
      <span>{t('PREVIEW_Masks_Empty')}</span>
    {:else}
      <div class="list" bind:this={area}>
        <Rows bind:this={list} count={entries.length} key={(i) => entries[i]?.choice.index ?? i}>
          {#snippet row(i)}
            {const entry = $derived(entries[i]!)}
            <button
              data-row={i}
              aria-pressed={entry.choice.id === selected?.id && entry.choice.index === selected?.index}
              onclick={() => select(entry.choice)}
              onkeydown={(event) => move(event, i)}
            >
              [{entry.choice.id}] {entry.name}
            </button>
          {/snippet}
        </Rows>
      </div>
    {/if}
  {/if}
</div>

<style>
  .masks {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    height: 100%;
  }
  .list {
    display: grid;
    min-height: 10rem;
    flex: 1;
    border: 1px solid var(--kit-line);
  }
  button {
    font: inherit;
    color: inherit;
    text-align: left;
    padding: 0 0.25rem;
    border: 0;
    background: none;
    width: 100%;
    height: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    cursor: pointer;
  }
  button:hover {
    background: var(--ImGui_Selection_Hover);
  }
  button[aria-pressed='true'] {
    background: var(--ImGui_Selection);
  }
  button:focus-visible {
    outline: 1px solid var(--kit-accent);
    outline-offset: -1px;
  }
</style>
