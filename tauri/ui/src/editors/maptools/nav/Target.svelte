<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Combo, RangeField, Select, t } from '$lib/kit'
  import type { Page, Model, Destination } from '../../../bindings/ed-maptools/nav'
  import { c, tip, modelId } from './state.svelte'

  const {
    page,
    replace,
    from,
    children,
  }: {
    page: Page
    replace?: Model
    from: number
    children: Snippet<[Destination | null]>
  } = $props()
  const roster = $derived(page.roster!)
  const slots = $derived(roster.models.filter((m) => m.slot))
  const options = $derived([
    ...(!roster.canAddError ? [{ value: 'Add', label: c('Model_Target_New') }] : []),
    ...(replace?.removable ? [{ value: 'Replace', label: c('Generate_Replace', replace.id) }] : []),
    ...(slots.length ? [{ value: 'Slot', label: c('Generate_Into_Slot') }] : []),
  ])
  let preferred = $state('Add')
  let slot = $state<number>()
  const firstFree = $derived.by(() => {
    const taken = new Set(page.items.map((i) => i.model))
    let id = from < 0 ? 900000 : from
    while (taken.has(id) && id < 999999) id++
    return Math.min(id, 999999)
  })
  let input = $state<{ from: number; id: number }>()
  const id = $derived(input?.from === from ? input.id : firstFree)
  const taken = $derived(page.items.some((item) => item.model === id))
  const target = $derived(options.some((s) => s.value === preferred) ? preferred : options[0]?.value)
  const entry = $derived(slots.find((m) => m.n === slot) ?? slots[0])
  const destination = $derived<Destination | null>(
    target === 'Slot' && entry
      ? { kind: 'Slot', n: entry.n }
      : target === 'Add' && !taken
        ? { kind: 'Add', id }
        : target === 'Replace' && replace?.removable
          ? { kind: 'Replace', n: replace.n }
          : null,
  )
  const stem = $derived(page.summary.nameBase.slice(1) + '_' + modelId(id))
</script>

{#if target}
  <Select
    {options}
    value={target}
    label={c('Model_Target_New')}
    tip={tip(target === 'Add' ? 'Model_Target_New' : target === 'Slot' ? 'Generate_Into_Slot' : 'Generate_Replace')}
    onselect={(v) => (preferred = v)}
  />
  {#if target === 'Add'}
    <RangeField
      value={id}
      label={c('Model_Target_New_Id_TT')}
      range={{ min: 0, max: 999999, perUnit: 1 }}
      bare
      onchange={(id) => (input = { from, id })}
    />
    {#if taken}
      <p class="warn">{c('Model_Target_New_Id_Taken', id)}</p>
    {:else}
      <p>
        {page.hasOSet ? c('Model_Target_New_Files', 'n' + stem, 'o' + stem) : c('Model_Target_New_File', 'n' + stem)}
      </p>
    {/if}
  {:else if target === 'Slot' && entry}
    <Combo
      label={c('Generate_Into_Slot')}
      tip={tip('Models_Slot')}
      value={String(entry.n)}
      options={slots.map((m) => ({ value: String(m.n), label: c('Models_Slot', m.id) }))}
      onselect={(v) => (slot = Number(v))}
    />
  {/if}
{/if}
{#if roster.canAddError}<p class="small">{t(roster.canAddError)}</p>{/if}
{@render children(destination)}
