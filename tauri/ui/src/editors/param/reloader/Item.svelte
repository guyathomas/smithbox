<!-- One item, with what can be chosen for it. -->
<script lang="ts">
  import { SvelteMap } from 'svelte/reactivity'
  import { useProject } from '$lib/api'
  import { Button, Checkbox, Combo, finishEdits, NumberField, t, tooltip } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { GiveItems, GiveRow } from '../../../bindings/ed-param/reloader'
  import Section from '../finders_compare/Section.svelte'
  import { wholeNumber } from '../ui_shell_lists/shared'
  import Outcome from './Outcome.svelte'
  import { keptOf } from './state.svelte'

  let { items, row, unavailable }: { items: GiveItems; row: GiveRow; unavailable: string | null } = $props()

  const api = useProject()
  const view = useView()
  const kept = keptOf(api)

  const chosen = $state({ quantity: 1, upgrade: 0, gem: -1, durability: -1 })
  /** By the field of the slot. The game rolls those that aren't here. */
  const slots = new SvelteMap<string, { value: number; label: string }>()
  let gem = $state('')
  let any = $state(false)

  /** A number that is out of range becomes the nearest one that isn't. */
  const commit = (key: keyof typeof chosen, min: number, max: number) => (text: string) => {
    const number = wholeNumber(text)
    if (number !== undefined) chosen[key] = Math.min(Math.max(number, min), max)
  }

  const RANDOM = ''
  const EMPTY = '-1'

  async function gems() {
    return [{ value: '-1', label: t('PARAM_Tools_ItemGib_Gem_None') }, ...(await api.call('param/give/gems'))]
  }

  function pickGem(value: string) {
    chosen.gem = Number(value)
    gem = ''
    if (value !== '-1')
      void gems().then((all) => {
        if (chosen.gem === Number(value)) gem = all.find((gem) => gem.value === value)?.label ?? ''
      })
  }

  const valuesOf = (field: string) => async () => [
    { value: RANDOM, label: t('PARAM_Tools_ItemGib_Designer_Random') },
    { value: EMPTY, label: t('PARAM_Tools_ItemGib_Designer_None') },
    ...(await api.call('param/give/values', { view: view.view, field, any })),
  ]

  async function pickValue(field: string, value: string) {
    if (value === RANDOM) return void slots.delete(field)
    const all = await valuesOf(field)()
    slots.set(field, { value: Number(value), label: all.find((choice) => choice.value === value)?.label ?? value })
  }

  function give() {
    finishEdits()
    const values = [...slots].map(([field, { value }]) => ({ field, value }))
    void kept.giveItems({ view: view.view, ...chosen, slots: values }, (count) => t('PARAM_Tools_ItemGib_Given', count))
  }
</script>

<Section title={t('PARAM_Tools_ItemGib_Item_Header')} tip={t('PARAM_Tools_ItemGib_Item_Header_TT')}>
  <p class="kit-selectable">{row.label}</p>
  {#if items.selected > 1}
    <p>
      {t(
        slots.size ? 'PARAM_Tools_ItemGib_Item_Designer_Active_Only' : 'PARAM_Tools_ItemGib_Item_Selected_Count',
        items.selected,
      )}
    </p>
  {/if}
</Section>
<Section
  title={t('PARAM_Tools_ItemGib_Number_of_Spawned_Items')}
  tip={t('PARAM_Tools_ItemGib_Number_of_Spawned_Items_TT')}
>
  <div {@attach tooltip(t('PARAM_Tools_ItemGib_Quantity_Input_TT'))}>
    <NumberField
      value={`${chosen.quantity}`}
      oncommit={commit('quantity', 1, 999)}
      label={t('PARAM_Tools_ItemGib_Number_of_Spawned_Items')}
    />
  </div>
</Section>
{#if items.upgrades}
  <Section title={t('PARAM_Tools_ItemGib_Reinforcement_Level')} tip={t('PARAM_Tools_ItemGib_Reinforcement_Level_TT')}>
    <div {@attach tooltip(t('PARAM_Tools_ItemGib_Reinforce_Input_TT', items.upgrades))}>
      <NumberField
        value={`${chosen.upgrade}`}
        oncommit={commit('upgrade', 0, items.upgrades)}
        label={t('PARAM_Tools_ItemGib_Reinforcement_Level')}
      />
    </div>
  </Section>
{/if}
{#if items.hasGem}
  <Section title={t('PARAM_Tools_ItemGib_Param_ID', 'EquipParamGem')} tip={t('PARAM_Tools_ItemGib_Gem_Pick_TT')}>
    <Combo
      value={`${chosen.gem}`}
      text={gem || (chosen.gem === -1 ? t('PARAM_Tools_ItemGib_Gem_None') : `${chosen.gem}`)}
      options={gems}
      onselect={pickGem}
      label={t('PARAM_Tools_ItemGib_Param_ID', 'EquipParamGem')}
    />
  </Section>
{/if}
{#if items.hasDurability}
  <Section title={t('PARAM_Tools_ItemGib_Durability')} tip={t('PARAM_Tools_ItemGib_Durability_TT')}>
    <div {@attach tooltip(t('PARAM_Tools_ItemGib_Durability_Input_TT'))}>
      <NumberField
        value={`${chosen.durability}`}
        oncommit={commit('durability', -1, 2 ** 31 - 1)}
        label={t('PARAM_Tools_ItemGib_Durability')}
      />
    </div>
  </Section>
{/if}
{#if items.designer}
  <Section title={t('PARAM_Tools_ItemGib_Designer_Header')} tip={t('PARAM_Tools_ItemGib_Designer_Header_TT')}>
    {#if items.designer.missing}
      <p>{items.designer.missing}</p>
    {:else if !items.designer.slots.length}
      <p>{t('PARAM_Tools_ItemGib_Designer_No_Slots')}</p>
    {:else}
      <Checkbox
        checked={any}
        onchange={(checked) => (any = checked)}
        tip={t('PARAM_Tools_ItemGib_Designer_Allow_Any_TT')}
      >
        {t('PARAM_Tools_ItemGib_Designer_Allow_Any')}
      </Checkbox>
      <div class="slots">
        {#each items.designer.slots as { field, name, pool } (field)}
          <span>{name}</span>
          <Combo
            value={`${slots.get(field)?.value ?? RANDOM}`}
            text={slots.get(field)?.label ?? t('PARAM_Tools_ItemGib_Designer_Random')}
            options={valuesOf(field)}
            onselect={(value) => pickValue(field, value)}
            label={name}
            tip={`${t('PARAM_Tools_ItemGib_Designer_Slot_Combo_TT')}\n${t('PARAM_Tools_ItemGib_Designer_Slot_TT', pool)}`}
          />
        {/each}
      </div>
    {/if}
  </Section>
{/if}
<Section title={t('PARAM_Tools_ItemGib_Actions_Header')} tip={t('PARAM_Tools_ItemGib_Actions_Header_TT')}>
  <div class="buttons">
    <Button
      primary
      disabled={unavailable ?? kept.giving}
      onclick={give}
      tip={t('PARAM_Tools_ItemGib_Action_Give_Item_TT')}
    >
      {t('PARAM_Tools_ItemGib_Action_Give_Item')}
    </Button>
    {#if items.designer}
      <Button
        disabled={!slots.size}
        onclick={() => slots.clear()}
        tip={t('PARAM_Tools_ItemGib_Action_Reset_Designer_TT')}
      >
        {t('PARAM_Tools_ItemGib_Action_Reset_Designer')}
      </Button>
    {/if}
  </div>
  <Outcome page="items" {unavailable} />
</Section>

<style>
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .buttons > :global(*) {
    flex: 1 0 auto;
  }

  .slots {
    display: grid;
    grid-template-columns: fit-content(40%) minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem 0.5rem;
  }
</style>
