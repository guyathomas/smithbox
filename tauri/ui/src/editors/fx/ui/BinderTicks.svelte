<!-- All binders with effects, to tick those that some effects are in. -->
<script lang="ts" module>
  /** How many of the effects are in each binder, by its path. */
  export type Ticks = Record<string, number>
  export const ticked = (ticks: Ticks) => Object.keys(ticks).filter((path) => ticks[path])
</script>

<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Checkbox, ErrorPanel, Rows, t, TextField } from '$lib/kit'

  interface Props {
    ticks: Ticks
    /** The number of effects. A tick puts all of them in. */
    total: number
  }
  let { ticks = $bindable(), total }: Props = $props()

  const api = useProject()
  const binders = resource(() => api.call('fx/binders'))
  let search = $state('')
  const shown = $derived(
    (binders.value ?? []).filter(({ name }) => name.toLowerCase().includes(search.trim().toLowerCase())),
  )
  const isNone = $derived(!ticked(ticks).length)
</script>

{#snippet line(at: number)}
  {const binder = $derived(shown[at])}
  {#if binder}
    {const count = $derived(ticks[binder.path] ?? 0)}
    {const isSome = $derived(count > 0 && count < total)}
    <div class="binder">
      <Checkbox
        checked={count === total}
        mixed={isSome}
        target={binder.path}
        tip={binder.path}
        onchange={(on, path) => void (ticks = { ...ticks, [path]: on ? total : 0 })}
      >
        {isSome ? `${binder.name}  (${t('FX_EffectList_Binders_Some', count, total)})` : binder.name}
      </Checkbox>
    </div>
  {/if}
{/snippet}

<div class="binders">
  <div oninput={(event) => (search = (event.target as HTMLInputElement).value)}>
    <TextField
      value={search}
      label={t('FX_EffectList_Binder_Search')}
      placeholder={t('FX_EffectList_Binder_Search')}
      oncommit={(typed) => void (search = typed)}
    />
  </div>
  {#if binders.error}<ErrorPanel error={binders.error} compact onretry={binders.refresh} />{/if}
  <div class="list">
    <Rows
      count={shown.length}
      row={line}
      key={(at) => shown[at]?.path ?? at}
      rowHeight={1.6}
      aria-label={t('FX_EffectList_Duplicate_Binders')}
    />
  </div>
  {#if isNone}<p class="warning" role="alert">{t('FX_EffectList_Binders_None')}</p>{/if}
</div>

<style>
  .binders {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .list {
    display: grid;
    height: 16rem;
    border: 1px solid var(--kit-line);
    overflow: hidden;
  }

  .binder {
    display: flex;
    align-items: center;
    height: 1.6rem;
    padding: 0 0.5rem;
    white-space: nowrap;
  }

  p {
    margin: 0;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
